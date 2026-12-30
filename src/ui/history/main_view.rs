use std::sync::Arc;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, Image, ImageFormat,
    KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Point, ScrollEvent, Subscription,
    Window, div, prelude::*, px, rgb,
};

use crate::core::clipboard::{self, WriteOutcome};
use crate::core::{ClipId, ClipKind, FolderId, HistoryStore, PartitionTarget, TimestampMs};
use crate::ui::ai::AiPanel;
use crate::ui::history::clip_card::{ClipCardEvent, ClipEntry};
use crate::ui::history::clip_list::{ClipList, ClipListState, EmptyState};
use crate::ui::history::context_menu::{
    ActiveMenu, ClipContextMenu, ClipContextMenuState, ClipMenuEvent, ClipSubmenu,
    FolderContextMenu, FolderContextMenuState, FolderMenuAction, FolderMenuEvent, MenuAction,
};
use crate::ui::history::control_bar::{
    ControlBar, ControlBarEvent, ControlHoverTarget, FolderPill, SearchMode,
};
use crate::ui::history::text_input::TextInput;
use crate::ui::paste;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};
use crate::ui::window_shell;

const COPY_FEEDBACK_DURATION: Duration = Duration::from_secs(1);
const INLINE_RENAME_MIN_WIDTH: f32 = 56.0;
const INLINE_RENAME_MAX_WIDTH: f32 = 220.0;

/// Tracks which interactive item currently holds pointer hover focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoveredTarget {
    Control(ControlHoverTarget),
    Clip(ClipId),
}

/// Ephemeral overlay shown above the history clip strip.
#[derive(Debug, Clone, Default)]
pub enum ActiveOverlay {
    #[default]
    None,
    AskAi {
        clip_id: ClipId,
        prompt: String,
        answer: Option<String>,
        is_loading: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FolderInputMode {
    Create,
    Rename(FolderId),
}

/// Root GPUI view for the bottom clipboard history panel backed by `HistoryStore`.
pub struct MainView {
    store: Entity<HistoryStore>,
    clip_list: ClipListState,
    folders: Vec<FolderPill>,
    selected_partition: PartitionTarget,
    hovered_target: Option<HoveredTarget>,
    copied_clip_id: Option<ClipId>,
    copied_feedback_generation: u64,
    menu: Option<ActiveMenu>,
    search_mode: SearchMode,
    search_query: String,
    search_input: Entity<TextInput>,
    folder_input_mode: Option<FolderInputMode>,
    folder_input: Entity<TextInput>,
    overlay: ActiveOverlay,
    theme: ThemeTokens,
    on_open_settings: Arc<dyn Fn() + 'static>,
    focus_handle: FocusHandle,
    was_active: bool,
    _activation_subscription: Subscription,
    _appearance_subscription: Subscription,
    _search_focus_subscription: Subscription,
    _search_blur_subscription: Subscription,
    _folder_blur_subscription: Subscription,
    _store_subscription: Subscription,
}

impl MainView {
    pub fn new(
        store: Entity<HistoryStore>,
        on_open_settings: Arc<dyn Fn() + 'static>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = theme::tokens(window.appearance());
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let s = crate::ui::i18n::strings();
        let search_placeholder = s.history_search_placeholder.clone();
        let folder_placeholder = s.history_folder_new_placeholder.clone();
        let search_input = cx.new(|cx| {
            let mut input = TextInput::new(search_placeholder, theme, cx);
            input.set_borderless(true);
            input
        });
        let folder_input = cx.new(|cx| TextInput::new(folder_placeholder, theme, cx));

        let weak_view = cx.weak_entity();
        search_input.update(cx, |input, _| {
            let on_submit_view = weak_view.clone();
            let on_cancel_view = weak_view.clone();
            input.set_callbacks(
                None,
                Some(Arc::new(move |text, window, cx| {
                    let query = text.to_string();
                    let _ = on_submit_view.update(cx, |this, cx| {
                        this.submit_search(query, window, cx);
                    });
                })),
                Some(Arc::new(move |window, cx| {
                    let _ = on_cancel_view.update(cx, |this, cx| {
                        this.abandon_search_if_editing(true, window, cx);
                    });
                })),
            );
        });

        let weak_folder_view = cx.weak_entity();
        folder_input.update(cx, |input, _| {
            let on_submit_view = weak_folder_view.clone();
            let on_cancel_view = weak_folder_view.clone();
            input.set_callbacks(
                None,
                Some(Arc::new(move |text, window, cx| {
                    let name = text.to_string();
                    let _ = on_submit_view.update(cx, |this, cx| {
                        this.submit_folder_input(name, window, cx);
                    });
                })),
                Some(Arc::new(move |window, cx| {
                    let _ = on_cancel_view.update(cx, |this, cx| {
                        this.close_folder_input(window, cx);
                    });
                })),
            );
        });

        let was_active = window.is_window_active();
        let activation_subscription =
            cx.observe_window_activation(window, |this, window, _cx| {
                let is_active = window.is_window_active();
                if is_active {
                    this.was_active = true;
                } else if this.was_active {
                    this.was_active = false;
                    // Discard any unsubmitted inline rename draft when the panel loses activation.
                    if matches!(this.folder_input_mode, Some(FolderInputMode::Rename(_))) {
                        this.folder_input_mode = None;
                    }
                    window.remove_window();
                }
            });

        let _appearance_subscription =
            cx.observe_window_appearance(window, |this, window, cx| {
                this.refresh_theme(window, cx);
            });

        let search_focus_handle = search_input.read(cx).focus_handle(cx);
        let _search_focus_subscription =
            cx.on_focus(&search_focus_handle, window, |this, window, cx| {
                if this.search_mode == SearchMode::Confirmed {
                    this.discard_folder_input(window, cx);
                    this.search_mode = SearchMode::Editing;
                    cx.notify();
                }
            });
        let _search_blur_subscription =
            cx.on_blur(&search_focus_handle, window, |this, window, cx| {
                this.abandon_search_if_editing(false, window, cx);
            });

        let folder_focus_handle = folder_input.read(cx).focus_handle(cx);
        let _folder_blur_subscription =
            cx.on_blur(&folder_focus_handle, window, |this, window, cx| {
                this.discard_folder_input(window, cx);
            });

        let store_subscription = cx.observe(&store, |this, _, cx| {
            this.refresh_from_store(None, cx);
            cx.notify();
        });

        let mut view = Self {
            store,
            clip_list: ClipListState::new(),
            folders: Vec::new(),
            selected_partition: PartitionTarget::Default,
            hovered_target: None,
            copied_clip_id: None,
            copied_feedback_generation: 0,
            menu: None,
            search_mode: SearchMode::Closed,
            search_query: String::new(),
            search_input,
            folder_input_mode: None,
            folder_input,
            overlay: ActiveOverlay::None,
            theme,
            on_open_settings,
            focus_handle,
            was_active,
            _activation_subscription: activation_subscription,
            _appearance_subscription,
            _search_focus_subscription,
            _search_blur_subscription,
            _folder_blur_subscription,
            _store_subscription: store_subscription,
        };
        view.refresh_from_store(None, cx);
        view
    }

    /// Re-resolve palette tokens after a theme setting update or OS appearance change.
    pub fn refresh_theme(&mut self, window: &Window, cx: &mut Context<Self>) {
        let next = theme::tokens(window.appearance());
        self.theme = next;
        self.search_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        self.folder_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        cx.notify();
    }

    /// Update localized labels and input placeholders after a runtime locale change.
    pub fn refresh_locale(&mut self, cx: &mut Context<Self>) {
        let s = crate::ui::i18n::strings();
        let search_placeholder = s.history_search_placeholder.clone();
        self.search_input.update(cx, |input, cx| {
            input.set_placeholder(search_placeholder, cx);
        });

        let folder_placeholder = match self.folder_input_mode {
            Some(FolderInputMode::Rename(_)) => s.history_folder_rename_placeholder.clone(),
            _ => s.history_folder_new_placeholder.clone(),
        };
        self.folder_input.update(cx, |input, cx| {
            input.set_placeholder(folder_placeholder, cx);
        });

        let default_name = s.history_default_pill.to_string();
        for pill in &mut self.folders {
            if matches!(pill.target, PartitionTarget::Default) {
                pill.name = default_name;
                break;
            }
        }
        cx.notify();
    }

    fn refresh_from_store(&mut self, preferred_index: Option<usize>, cx: &mut Context<Self>) {
        let partition = self.selected_partition.clone();
        let query = self.search_query.clone();

        let (folders, clips_result) = self.store.update(cx, |store, _| {
            let paths = store.paths().clone();
            let clips_result = store.search(&partition, &query).map(|refs| {
                refs.into_iter()
                    .map(|clip| {
                        let image_file = clip
                            .image_path
                            .as_deref()
                            .map(|rel| paths.image_path_from_rel(rel));
                        let app_icon = icons::app_icon_for_source(&clip.source_app);
                        ClipEntry {
                            clip: clip.clone(),
                            image_file,
                            app_icon,
                        }
                    })
                    .collect::<Vec<_>>()
            });

            let mut folders = Vec::with_capacity(store.folders().len() + 1);
            folders.push(FolderPill {
                target: PartitionTarget::Default,
                name: crate::ui::i18n::strings().history_default_pill.to_string(),
                color: None,
                count: Some(store.default_clips().len()),
            });
            for folder in store.folders() {
                folders.push(FolderPill {
                    target: PartitionTarget::Folder(folder.meta.id.clone()),
                    name: folder.meta.name.clone(),
                    color: Some(folder.meta.color),
                    count: folder.clips().map(|list| list.len()),
                });
            }
            (folders, clips_result)
        });

        self.folders = folders;
        if let Some(FolderInputMode::Rename(editing_id)) = &self.folder_input_mode
            && !self
                .folders
                .iter()
                .any(|pill| matches!(&pill.target, PartitionTarget::Folder(id) if id == editing_id))
        {
            self.folder_input_mode = None;
        }
        match clips_result {
            Ok(clips) => {
                let empty_state = if !self.search_query.trim().is_empty() {
                    EmptyState::Search
                } else {
                    match self.selected_partition {
                        PartitionTarget::Default => EmptyState::Default,
                        PartitionTarget::Folder(_) => EmptyState::Folder,
                    }
                };
                tracing::debug!(
                    partition = ?partition,
                    query_len = self.search_query.trim().chars().count(),
                    matches = clips.len(),
                    empty_state = ?empty_state,
                    "refreshed history clip list"
                );
                self.clip_list.set_clips(clips, empty_state, preferred_index);
            }
            Err(err) => {
                tracing::error!(partition = ?partition, error = %err, "failed to load partition clips");
                self.clip_list
                    .set_clips(Vec::new(), EmptyState::LoadError, preferred_index);
            }
        }
    }

    fn set_hovered(&mut self, target: HoveredTarget, is_hovered: bool, cx: &mut Context<Self>) {
        if is_hovered {
            if self.hovered_target.as_ref() != Some(&target) {
                self.hovered_target = Some(target);
                cx.notify();
            }
        } else if self.hovered_target.as_ref() == Some(&target) {
            self.hovered_target = None;
            cx.notify();
        }
    }

    fn submit_search(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        if query.trim().is_empty() {
            self.search_input.update(cx, |input, cx| {
                input.focus(window, cx);
            });
            return;
        }
        self.search_query = query;
        // Transition out of `Editing` before shifting focus so `on_blur` does not roll back.
        self.search_mode = SearchMode::Confirmed;
        self.menu = None;
        self.clip_list.clear_selection();
        self.clip_list.reset_scroll();
        self.refresh_from_store(None, cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_folder_input_if_active(window, cx);
        self.menu = None;
        let previous_mode = self.search_mode;
        self.search_mode = SearchMode::Editing;
        self.search_input.update(cx, |input, cx| {
            if previous_mode == SearchMode::Closed {
                input.clear(window, cx);
            } else {
                input.select_all_text(window, cx);
            }
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn abandon_search_if_editing(
        &mut self,
        restore_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_mode != SearchMode::Editing {
            return;
        }
        if self.search_query.is_empty() {
            self.search_mode = SearchMode::Closed;
            self.search_input.update(cx, |input, cx| {
                input.clear(window, cx);
            });
        } else {
            let committed = self.search_query.clone();
            self.search_mode = SearchMode::Confirmed;
            self.search_input.update(cx, |input, cx| {
                input.set_text(committed, window, cx);
            });
        }
        if restore_focus {
            self.focus_handle.focus(window, cx);
        }
        cx.notify();
    }

    fn handle_search_button_click(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.search_mode {
            SearchMode::Closed => self.open_search(window, cx),
            SearchMode::Editing => {
                let query = self.search_input.read(cx).text().to_string();
                self.submit_search(query, window, cx);
            }
            SearchMode::Confirmed => self.close_search(window, cx),
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.search_mode != SearchMode::Closed || !self.search_query.is_empty();
        self.search_mode = SearchMode::Closed;
        self.search_query.clear();
        self.search_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.focus_handle.focus(window, cx);
        if changed {
            self.clip_list.clear_selection();
            self.clip_list.reset_scroll();
            self.refresh_from_store(None, cx);
            cx.notify();
        }
    }

    fn switch_partition(
        &mut self,
        target: PartitionTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_folder_input_if_active(window, cx);
        self.abandon_search_if_editing(false, window, cx);
        self.menu = None;
        let same_partition = self.selected_partition == target;
        let had_search = self.search_mode != SearchMode::Closed || !self.search_query.is_empty();
        if same_partition && !had_search {
            cx.notify();
            return;
        }

        self.selected_partition = target.clone();
        tracing::debug!(partition = ?target, "switched history partition");
        self.search_mode = SearchMode::Closed;
        self.search_query.clear();
        self.search_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.clip_list.clear_selection();
        self.clip_list.reset_scroll();
        self.focus_handle.focus(window, cx);
        self.refresh_from_store(None, cx);
        cx.notify();
    }

    fn open_create_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.abandon_search_if_editing(false, window, cx);
        self.cancel_folder_input_if_active(window, cx);
        self.menu = None;
        self.folder_input_mode = Some(FolderInputMode::Create);
        let placeholder = crate::ui::i18n::strings().history_folder_new_placeholder.clone();
        self.folder_input.update(cx, |input, cx| {
            input.set_borderless(true);
            input.set_auto_width(None);
            input.set_text_color(None);
            input.set_font_weight(None);
            input.set_placeholder(placeholder, cx);
            input.clear(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn open_rename_folder(
        &mut self,
        folder_id: FolderId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.abandon_search_if_editing(false, window, cx);
        self.cancel_folder_input_if_active(window, cx);
        let (current_name, base_bg): (String, Hsla) = self
            .folders
            .iter()
            .find(|pill| pill.target == PartitionTarget::Folder(folder_id.clone()))
            .map(|pill| {
                let bg = pill
                    .color
                    .map(|hex| rgb(hex).into())
                    .unwrap_or_else(|| self.theme.pill_all_active.into());
                (pill.name.clone(), bg)
            })
            .unwrap_or_else(|| (String::new(), self.theme.pill_all_active.into()));
        let is_active = self.selected_partition == PartitionTarget::Folder(folder_id.clone());
        let pill_text_color: Hsla = if theme::is_light_background(base_bg) {
            self.theme.header_ink.into()
        } else {
            self.theme.pill_text.into()
        };
        let font_weight = if is_active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        };
        self.menu = None;
        self.folder_input_mode = Some(FolderInputMode::Rename(folder_id));
        let placeholder = crate::ui::i18n::strings()
            .history_folder_rename_placeholder
            .clone();
        self.folder_input.update(cx, |input, cx| {
            input.set_borderless(true);
            input.set_auto_width(Some((
                px(INLINE_RENAME_MIN_WIDTH),
                px(INLINE_RENAME_MAX_WIDTH),
            )));
            input.set_text_color(Some(pill_text_color));
            input.set_font_weight(Some(font_weight));
            input.set_placeholder(placeholder, cx);
            input.set_text(current_name, window, cx);
            input.select_all_text(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn discard_folder_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_input_mode.take().is_some() {
            self.folder_input.update(cx, |input, cx| {
                input.clear(window, cx);
            });
            cx.notify();
        }
    }

    fn cancel_folder_input_if_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_input_mode.is_some() {
            self.close_folder_input(window, cx);
        }
    }

    fn discard_active_inputs(
        &mut self,
        restore_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.abandon_search_if_editing(restore_focus, window, cx);
        if restore_focus {
            self.cancel_folder_input_if_active(window, cx);
        } else {
            self.discard_folder_input(window, cx);
        }
    }

    fn close_folder_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder_input_mode.take().is_some() {
            self.folder_input.update(cx, |input, cx| {
                input.clear(window, cx);
            });
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    fn submit_folder_input(&mut self, raw_name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.folder_input_mode.clone() else {
            return;
        };
        let trimmed = raw_name.trim().to_string();
        if trimmed.is_empty() {
            if matches!(mode, FolderInputMode::Create) {
                self.folder_input.update(cx, |input, cx| {
                    input.focus(window, cx);
                });
                return;
            }
            self.close_folder_input(window, cx);
            return;
        }
        self.folder_input_mode = None;
        self.store.update(cx, |store, _| match mode {
            FolderInputMode::Create => {
                let color = theme::web_safe_color_hex_for_name(&trimmed);
                store.create_folder(trimmed, color, TimestampMs::now());
            }
            FolderInputMode::Rename(folder_id) => {
                store.rename_folder(&folder_id, trimmed);
            }
        });
        self.refresh_from_store(None, cx);
        self.folder_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    fn open_folder_menu(
        &mut self,
        folder_id: FolderId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.discard_active_inputs(true, window, cx);
        self.menu = Some(ActiveMenu::Folder(FolderContextMenuState {
            folder_id,
            position,
        }));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn has_custom_folders(&self) -> bool {
        self.folders
            .iter()
            .any(|pill| matches!(pill.target, PartitionTarget::Folder(_)))
    }

    fn open_clip_menu(
        &mut self,
        clip_id: ClipId,
        clip_kind: ClipKind,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.discard_active_inputs(true, window, cx);
        let clip_pinned = self
            .clip_list
            .find(&clip_id)
            .is_some_and(|entry| entry.clip.pinned);
        self.clip_list.selected_clip_id = Some(clip_id.clone());
        self.menu = Some(ActiveMenu::Clip(ClipContextMenuState::new(
            clip_id,
            clip_kind,
            clip_pinned,
            position,
        )));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn handle_control_bar_event(
        &mut self,
        event: ControlBarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ControlBarEvent::Hover(target, hovered) => {
                self.set_hovered(HoveredTarget::Control(target), hovered, cx);
            }
            ControlBarEvent::SearchClick => self.handle_search_button_click(window, cx),
            ControlBarEvent::SearchInputClear => {
                if self.search_input.read(cx).text().trim().is_empty() {
                    self.close_search(window, cx);
                } else {
                    self.search_input.update(cx, |input, cx| {
                        input.clear(window, cx);
                        input.focus(window, cx);
                    });
                }
            }
            ControlBarEvent::FolderClick(target) => self.switch_partition(target, window, cx),
            ControlBarEvent::FolderContextMenu(folder_id, position) => {
                self.open_folder_menu(folder_id, position, window, cx);
            }
            ControlBarEvent::AddFolderClick => {
                if self.folder_input_mode == Some(FolderInputMode::Create) {
                    let name = self.folder_input.read(cx).text().to_string();
                    self.submit_folder_input(name, window, cx);
                } else {
                    self.open_create_folder(window, cx);
                }
            }
            ControlBarEvent::FolderInputClear => {
                if self.folder_input.read(cx).text().trim().is_empty() {
                    self.close_folder_input(window, cx);
                } else {
                    self.folder_input.update(cx, |input, cx| {
                        input.clear(window, cx);
                        input.focus(window, cx);
                    });
                }
            }
            ControlBarEvent::FolderInputConfirm => {
                let name = self.folder_input.read(cx).text().to_string();
                self.submit_folder_input(name, window, cx);
            }
            ControlBarEvent::MoreClick => {
                self.discard_active_inputs(false, window, cx);
                self.was_active = false;
                window.remove_window();
                (self.on_open_settings)();
            }
        }
    }

    fn handle_clip_card_event(
        &mut self,
        event: ClipCardEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ClipCardEvent::Hover(clip_id, hovered) => {
                self.set_hovered(HoveredTarget::Clip(clip_id), hovered, cx);
            }
            ClipCardEvent::Click(clip_id) => {
                if self.menu.take().is_some() {
                    cx.notify();
                    return;
                }
                self.paste_clip(&clip_id, window, cx);
            }
            ClipCardEvent::Copy(clip_id) => {
                self.discard_active_inputs(true, window, cx);
                self.copy_clip_with_feedback(clip_id, cx);
            }
            ClipCardEvent::ContextMenu(clip_id, clip_kind, position) => {
                self.open_clip_menu(clip_id, clip_kind, position, window, cx);
            }
        }
    }

    fn handle_clip_menu_event(&mut self, event: ClipMenuEvent, cx: &mut Context<Self>) {
        match event {
            ClipMenuEvent::Dismiss => self.close_menu(cx),
            ClipMenuEvent::SubmenuOpen(submenu) => {
                let has_custom_folders = self.has_custom_folders();
                if let Some(ActiveMenu::Clip(menu)) = self.menu.as_mut() {
                    let next = match submenu {
                        Some(ClipSubmenu::MoveTo) if has_custom_folders => {
                            Some(ClipSubmenu::MoveTo)
                        }
                        Some(ClipSubmenu::AiAnalyze) if menu.clip_kind == ClipKind::Text => {
                            Some(ClipSubmenu::AiAnalyze)
                        }
                        _ => None,
                    };
                    if menu.open_submenu != next {
                        menu.open_submenu = next;
                        cx.notify();
                    }
                }
            }
            ClipMenuEvent::Action(action) => {
                if !matches!(self.menu, Some(ActiveMenu::Clip(_))) {
                    return;
                }
                let Some(ActiveMenu::Clip(menu)) = self.menu.take() else {
                    return;
                };
                match action {
                    MenuAction::Copy => {
                        self.copy_clip_with_feedback(menu.clip_id, cx);
                        return;
                    }
                    MenuAction::Pin => {
                        let partition = self.selected_partition.clone();
                        let clip_id = menu.clip_id;
                        let next_pinned = !menu.clip_pinned;
                        let updated = self
                            .store
                            .update(cx, |store, _| {
                                store.set_pinned(
                                    &partition,
                                    &clip_id,
                                    next_pinned,
                                    TimestampMs::now(),
                                )
                            });
                        match updated {
                            Ok(true) => self.refresh_from_store(None, cx),
                            Ok(false) => {}
                            Err(err) => {
                                tracing::error!(
                                    clip_id = %clip_id.0,
                                    error = %err,
                                    "failed to update pin state for clip"
                                );
                            }
                        }
                    }
                    MenuAction::MoveTo(target_folder_id) => {
                        let removed_index = self.clip_list.index_of(&menu.clip_id);
                        let from = self.selected_partition.clone();
                        let to = PartitionTarget::Folder(target_folder_id.clone());
                        let clip_id = menu.clip_id;
                        let moved = self.store.update(cx, |store, _| {
                            store.move_clip(&from, &to, &clip_id, TimestampMs::now())
                        });
                        match moved {
                            Ok(true) => self.refresh_from_store(removed_index, cx),
                            Ok(false) => {}
                            Err(err) => {
                                tracing::error!(
                                    clip_id = %clip_id.0,
                                    folder_id = %target_folder_id.0,
                                    error = %err,
                                    "failed to move clip to folder"
                                );
                            }
                        }
                    }
                    MenuAction::Delete => {
                        let removed_index = self.clip_list.index_of(&menu.clip_id);
                        let partition = self.selected_partition.clone();
                        let clip_id = menu.clip_id;
                        let deleted = self
                            .store
                            .update(cx, |store, _| store.delete_clip(&partition, &clip_id));
                        match deleted {
                            Ok(true) => self.refresh_from_store(removed_index, cx),
                            Ok(false) => {}
                            Err(err) => {
                                tracing::error!(
                                    clip_id = %clip_id.0,
                                    error = %err,
                                    "failed to delete clip"
                                );
                            }
                        }
                    }
                    MenuAction::AiAnalyze(preset) => {
                        self.overlay = ActiveOverlay::AskAi {
                            clip_id: menu.clip_id,
                            prompt: preset.prompt(),
                            answer: None,
                            is_loading: false,
                        };
                    }
                }
                cx.notify();
            }
        }
    }

    fn handle_folder_menu_event(
        &mut self,
        event: FolderMenuEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FolderMenuEvent::Dismiss => self.close_menu(cx),
            FolderMenuEvent::Action(action) => {
                if !matches!(self.menu, Some(ActiveMenu::Folder(_))) {
                    return;
                }
                let Some(ActiveMenu::Folder(menu)) = self.menu.take() else {
                    return;
                };
                match action {
                    FolderMenuAction::Rename => {
                        self.open_rename_folder(menu.folder_id, window, cx);
                    }
                    FolderMenuAction::Delete => {
                        self.store.update(cx, |store, _| {
                            store.delete_folder(&menu.folder_id);
                        });
                        if self.selected_partition == PartitionTarget::Folder(menu.folder_id) {
                            self.selected_partition = PartitionTarget::Default;
                            self.search_mode = SearchMode::Closed;
                            self.search_query.clear();
                            self.search_input.update(cx, |input, cx| {
                                input.clear(window, cx);
                            });
                            self.clip_list.clear_selection();
                            self.clip_list.reset_scroll();
                        }
                        self.refresh_from_store(None, cx);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn copy_clip_to_clipboard(&self, clip_id: &ClipId, cx: &mut Context<Self>) -> bool {
        let Some(entry) = self.clip_list.find(clip_id) else {
            return false;
        };
        let ok = match entry.clip.kind {
            ClipKind::Text => match clipboard::write_text(&entry.clip.content) {
                WriteOutcome::Handled(ok) => ok,
                WriteOutcome::UseGpui => {
                    clipboard::mark_self_write_hash(entry.clip.content_hash.clone());
                    cx.write_to_clipboard(ClipboardItem::new_string(entry.clip.content.clone()));
                    true
                }
            },
            ClipKind::Image => match self.store.read(cx).read_image_bytes(&entry.clip) {
                Ok(bytes) => match clipboard::write_image_png(&bytes) {
                    WriteOutcome::Handled(ok) => ok,
                    WriteOutcome::UseGpui => {
                        let image = Image::from_bytes(ImageFormat::Png, bytes);
                        clipboard::mark_self_write_hash(entry.clip.content_hash.clone());
                        cx.write_to_clipboard(ClipboardItem::new_image(&image));
                        true
                    }
                },
                Err(err) => {
                    tracing::error!(
                        clip_id = %entry.clip.id.0,
                        error = %err,
                        "failed to read image clip"
                    );
                    false
                }
            },
        };
        if ok {
            tracing::info!(clip_id = %clip_id.0, kind = ?entry.clip.kind, "copied clip to clipboard");
        }
        ok
    }

    fn show_copy_feedback(&mut self, clip_id: ClipId, cx: &mut Context<Self>) {
        self.copied_feedback_generation = self.copied_feedback_generation.wrapping_add(1);
        let generation = self.copied_feedback_generation;
        self.copied_clip_id = Some(clip_id);
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(COPY_FEEDBACK_DURATION)
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.copied_feedback_generation == generation {
                    view.copied_clip_id = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn copy_clip_with_feedback(&mut self, clip_id: ClipId, cx: &mut Context<Self>) {
        if self.copy_clip_to_clipboard(&clip_id, cx) {
            self.show_copy_feedback(clip_id, cx);
        }
    }

    fn close_panel(&mut self, window: &mut Window) {
        tracing::debug!("closing history panel");
        self.was_active = false;
        window.remove_window();
        window_shell::restore_focus();
    }

    fn paste_clip(&mut self, clip_id: &ClipId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.copy_clip_to_clipboard(clip_id, cx) {
            return;
        }
        tracing::info!(clip_id = %clip_id.0, "auto-pasting clip");
        self.clip_list.selected_clip_id = Some(clip_id.clone());
        self.menu = None;
        self.close_panel(window);
        paste::send_paste();
    }

    fn start_type_to_search(
        &mut self,
        initial_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_mode = SearchMode::Editing;
        self.search_input.update(cx, |input, cx| {
            input.set_text(initial_text.to_string(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn close_overlay(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.overlay, ActiveOverlay::None) {
            self.overlay = ActiveOverlay::None;
            cx.notify();
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        if (modifiers.control || modifiers.platform) && key == "f" {
            self.open_search(window, cx);
            cx.stop_propagation();
            return;
        }

        match key {
            "escape" => {
                if self.menu.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                } else if self.folder_input_mode.is_some() {
                    self.close_folder_input(window, cx);
                    cx.stop_propagation();
                } else if self.search_mode == SearchMode::Editing {
                    self.abandon_search_if_editing(true, window, cx);
                    cx.stop_propagation();
                } else if !matches!(self.overlay, ActiveOverlay::None) {
                    self.overlay = ActiveOverlay::None;
                    cx.stop_propagation();
                    cx.notify();
                } else {
                    self.close_panel(window);
                    cx.stop_propagation();
                }
            }
            "left" => {
                if self.menu.is_some() || !matches!(self.overlay, ActiveOverlay::None) {
                    return;
                }
                if self.clip_list.move_selection(-1) {
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "right" => {
                if self.menu.is_some() || !matches!(self.overlay, ActiveOverlay::None) {
                    return;
                }
                if self.clip_list.move_selection(1) {
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "enter" => {
                if self.menu.is_some() || !matches!(self.overlay, ActiveOverlay::None) {
                    return;
                }
                if let Some(clip_id) = self.clip_list.selected_clip_id.clone() {
                    self.paste_clip(&clip_id, window, cx);
                    cx.stop_propagation();
                }
            }
            _ => {
                if !self.focus_handle.is_focused(window)
                    || self.menu.is_some()
                    || !matches!(self.overlay, ActiveOverlay::None)
                    || self.folder_input_mode.is_some()
                    || self.search_mode == SearchMode::Editing
                {
                    return;
                }
                if let Some(text) = printable_search_text(&event.keystroke) {
                    self.start_type_to_search(text, window, cx);
                    cx.stop_propagation();
                }
            }
        }
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed_menu = self.menu.take().is_some();
        let scrolled = self.clip_list.handle_scroll_wheel(event);
        if closed_menu || scrolled {
            cx.notify();
        }
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hovered_control = match &self.hovered_target {
            Some(HoveredTarget::Control(target)) => Some(target),
            _ => None,
        };
        let hovered_clip_id = match &self.hovered_target {
            Some(HoveredTarget::Clip(id)) => Some(id),
            _ => None,
        };

        let weak_bar = cx.weak_entity();
        let on_control_bar_event = Arc::new(
            move |event: ControlBarEvent, window: &mut Window, cx: &mut gpui::App| {
                let _ = weak_bar.update(cx, |this, cx| {
                    this.handle_control_bar_event(event, window, cx);
                });
            },
        );

        let weak_list = cx.weak_entity();
        let on_clip_event = Arc::new(
            move |event: ClipCardEvent, window: &mut Window, cx: &mut gpui::App| {
                let _ = weak_list.update(cx, |this, cx| {
                    this.handle_clip_card_event(event, window, cx);
                });
            },
        );

        let create_folder_input = matches!(self.folder_input_mode, Some(FolderInputMode::Create))
            .then_some(&self.folder_input);
        let inline_rename = match &self.folder_input_mode {
            Some(FolderInputMode::Rename(folder_id)) => Some((folder_id, &self.folder_input)),
            _ => None,
        };
        let control_bar = ControlBar {
            folders: &self.folders,
            selected_partition: &self.selected_partition,
            hovered: hovered_control,
            search_mode: self.search_mode,
            search_input: &self.search_input,
            create_folder_input,
            inline_rename,
            on_event: on_control_bar_event,
            theme: self.theme,
        };
        let clip_list = ClipList {
            state: &self.clip_list,
            hovered_clip_id,
            copied_clip_id: self.copied_clip_id.as_ref(),
            on_event: on_clip_event,
            theme: self.theme,
        };

        let mut panel = div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    this.discard_active_inputs(true, window, cx);
                }),
            )
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(self.theme.background)
            .text_color(self.theme.text_primary)
            .child(
                div()
                    .h(px(layout::CONTROL_BAR_HEIGHT))
                    .flex_shrink_0()
                    .child(control_bar.render_element()),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .on_scroll(cx.listener(Self::handle_scroll_wheel))
                    .child(clip_list.render_element()),
            );

        if let ActiveOverlay::AskAi {
            prompt,
            answer,
            is_loading,
            ..
        } = &self.overlay
        {
            let weak_close_ai = cx.weak_entity();
            let on_close = Arc::new(move |cx: &mut gpui::App| {
                let _ = weak_close_ai.update(cx, |this, cx| {
                    this.close_overlay(cx);
                });
            });
            panel = panel.child(
                AiPanel {
                    prompt,
                    answer: answer.as_deref(),
                    is_loading: *is_loading,
                    on_close,
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        match &self.menu {
            None => {}
            Some(ActiveMenu::Clip(menu_state)) => {
                let move_folders: Vec<(FolderId, String)> = self
                    .folders
                    .iter()
                    .filter_map(|pill| match &pill.target {
                        PartitionTarget::Folder(id) => Some((id.clone(), pill.name.clone())),
                        PartitionTarget::Default => None,
                    })
                    .collect();
                let weak_menu = cx.weak_entity();
                let on_event = Arc::new(
                    move |event: ClipMenuEvent, _window: &mut Window, cx: &mut gpui::App| {
                        let _ = weak_menu.update(cx, |this, cx| {
                            this.handle_clip_menu_event(event, cx);
                        });
                    },
                );
                panel = panel.child(
                    ClipContextMenu {
                        state: menu_state,
                        move_folders: &move_folders,
                        viewport: window.viewport_size(),
                        on_event,
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
            Some(ActiveMenu::Folder(folder_menu_state)) => {
                let weak_menu = cx.weak_entity();
                let on_event = Arc::new(
                    move |event: FolderMenuEvent, window: &mut Window, cx: &mut gpui::App| {
                        let _ = weak_menu.update(cx, |this, cx| {
                            this.handle_folder_menu_event(event, window, cx);
                        });
                    },
                );
                panel = panel.child(
                    FolderContextMenu {
                        state: folder_menu_state,
                        viewport: window.viewport_size(),
                        on_event,
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
        }

        window_shell::frame_panel(panel, self.theme)
    }
}

fn printable_search_text(keystroke: &Keystroke) -> Option<&str> {
    if !keystroke.modifiers.is_subset_of(&Modifiers::shift()) {
        return None;
    }
    let text = keystroke.key_char.as_deref()?;
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keystroke_with_char(key: &str, key_char: Option<&str>, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.to_string(),
            key_char: key_char.map(str::to_string),
        }
    }

    #[test]
    fn printable_search_text_accepts_letters_digits_and_symbols_with_optional_shift() {
        assert_eq!(
            printable_search_text(&keystroke_with_char("a", Some("a"), Modifiers::none())),
            Some("a")
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("a", Some("A"), Modifiers::shift())),
            Some("A")
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("1", Some("1"), Modifiers::none())),
            Some("1")
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("1", Some("!"), Modifiers::shift())),
            Some("!")
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("/", Some("/"), Modifiers::none())),
            Some("/")
        );
    }

    #[test]
    fn printable_search_text_rejects_shortcuts_whitespace_and_control_keys() {
        assert_eq!(
            printable_search_text(&keystroke_with_char("c", Some("c"), Modifiers::control())),
            None
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("v", Some("v"), Modifiers::command())),
            None
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("a", Some("a"), Modifiers::alt())),
            None
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("space", Some(" "), Modifiers::none())),
            None
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("tab", Some("\t"), Modifiers::none())),
            None
        );
        assert_eq!(
            printable_search_text(&keystroke_with_char("backspace", None, Modifiers::none())),
            None
        );
    }
}
