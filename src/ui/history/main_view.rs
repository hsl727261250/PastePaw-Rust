use std::sync::Arc;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, Entity, FocusHandle, Image, ImageFormat, KeyDownEvent, Pixels, Point,
    ScrollEvent, ScrollHandle, Subscription, Window, div, point, prelude::*, px,
};

use crate::core::clipboard;
use crate::core::{ClipId, ClipKind, FolderId, HistoryStore, PartitionTarget, TimestampMs};
use crate::ui::ai::AiPanel;
use crate::ui::history::clip_card::ClipEntry;
use crate::ui::history::clip_list::{ClipList, EmptyState};
use crate::ui::history::context_menu::{
    ClipContextMenu, ClipContextMenuState, FolderContextMenu, FolderContextMenuState,
    FolderMenuAction, MenuAction,
};
use crate::ui::history::control_bar::{ControlBar, ControlHoverTarget, FolderPill};
use crate::ui::history::text_input::TextInput;
use crate::ui::paste;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;
use crate::ui::window_shell;

const COPY_FEEDBACK_DURATION: Duration = Duration::from_secs(1);
const DEFAULT_PILL_NAME: &str = "Default";

/// Compute the next selected clip index when moving left/right without wrapping.
fn clamped_selection_index(current: Option<usize>, delta: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    let next = match current {
        Some(idx) => (idx as isize + delta).clamp(0, last as isize) as usize,
        None if delta >= 0 => 0,
        None => last,
    };
    Some(next)
}

/// Choose the fallback clip ID after removing the item at `removed_index`.
fn selection_after_removal(entries: &[ClipEntry], removed_index: usize) -> Option<ClipId> {
    if entries.is_empty() {
        return None;
    }
    let idx = removed_index.min(entries.len() - 1);
    Some(entries[idx].clip.id.clone())
}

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
    pub clips: Vec<ClipEntry>,
    pub folders: Vec<FolderPill>,
    pub selected_partition: PartitionTarget,
    pub selected_clip_id: Option<ClipId>,
    pub hovered_target: Option<HoveredTarget>,
    pub copied_clip_id: Option<ClipId>,
    copied_feedback_generation: u64,
    pub context_menu: Option<ClipContextMenuState>,
    folder_menu: Option<FolderContextMenuState>,
    empty_state: EmptyState,
    search_open: bool,
    search_query: String,
    search_input: Entity<TextInput>,
    folder_input_mode: Option<FolderInputMode>,
    folder_input: Entity<TextInput>,
    pub overlay: ActiveOverlay,
    pub theme: ThemeTokens,
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    was_active: bool,
    _activation_subscription: Subscription,
    _store_subscription: Subscription,
}

impl MainView {
    pub fn new(
        store: Entity<HistoryStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = ThemeTokens::default();
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let search_input = cx.new(|cx| TextInput::new("Search clips...", theme, cx));
        let folder_input = cx.new(|cx| TextInput::new("New folder...", theme, cx));

        let weak_view = cx.weak_entity();
        search_input.update(cx, |input, _| {
            let on_change_view = weak_view.clone();
            let on_submit_view = weak_view.clone();
            let on_cancel_view = weak_view.clone();
            input.set_callbacks(
                Some(Arc::new(move |text, _window, cx| {
                    let query = text.to_string();
                    let _ = on_change_view.update(cx, |this, cx| {
                        this.set_search_query(query, cx);
                    });
                })),
                Some(Arc::new(move |text, window, cx| {
                    let query = text.to_string();
                    let _ = on_submit_view.update(cx, |this, cx| {
                        this.submit_search(query, window, cx);
                    });
                })),
                Some(Arc::new(move |window, cx| {
                    let _ = on_cancel_view.update(cx, |this, cx| {
                        this.close_search(window, cx);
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
                    window.remove_window();
                }
            });

        let store_subscription = cx.observe(&store, |this, _, cx| {
            this.refresh_from_store(None, cx);
            cx.notify();
        });

        let mut view = Self {
            store,
            clips: Vec::new(),
            folders: Vec::new(),
            selected_partition: PartitionTarget::Default,
            selected_clip_id: None,
            hovered_target: None,
            copied_clip_id: None,
            copied_feedback_generation: 0,
            context_menu: None,
            folder_menu: None,
            empty_state: EmptyState::Default,
            search_open: false,
            search_query: String::new(),
            search_input,
            folder_input_mode: None,
            folder_input,
            overlay: ActiveOverlay::None,
            theme,
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            was_active,
            _activation_subscription: activation_subscription,
            _store_subscription: store_subscription,
        };
        view.refresh_from_store(None, cx);
        view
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
                name: DEFAULT_PILL_NAME.to_string(),
                count: Some(store.default_clips().len()),
            });
            for folder in store.folders() {
                folders.push(FolderPill {
                    target: PartitionTarget::Folder(folder.meta.id.clone()),
                    name: folder.meta.name.clone(),
                    count: folder.clips().map(|list| list.len()),
                });
            }
            (folders, clips_result)
        });

        self.folders = folders;
        match clips_result {
            Ok(clips) => {
                self.clips = clips;
                self.empty_state = if !self.search_query.trim().is_empty() {
                    EmptyState::Search
                } else {
                    match self.selected_partition {
                        PartitionTarget::Default => EmptyState::Default,
                        PartitionTarget::Folder(_) => EmptyState::Folder,
                    }
                };
            }
            Err(err) => {
                eprintln!("pastepaw-rust: failed to load partition clips: {err}");
                self.clips.clear();
                self.empty_state = EmptyState::LoadError;
            }
        }

        if let Some(index) = preferred_index {
            self.selected_clip_id = selection_after_removal(&self.clips, index);
        } else if self
            .selected_clip_id
            .as_ref()
            .is_some_and(|id| self.clips.iter().any(|entry| &entry.clip.id == id))
        {
            // Keep existing selection.
        } else {
            self.selected_clip_id = self.clips.first().map(|entry| entry.clip.id.clone());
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
        self.search_query = query;
        self.context_menu = None;
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.refresh_from_store(None, cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.search_query == query {
            return;
        }
        self.search_query = query;
        self.context_menu = None;
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.refresh_from_store(None, cx);
        cx.notify();
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.folder_menu = None;
        self.folder_input_mode = None;
        if !self.search_open {
            self.search_open = true;
            self.search_input.update(cx, |input, cx| {
                input.focus(window, cx);
            });
        } else {
            self.search_input.update(cx, |input, cx| {
                input.select_all_text(window, cx);
                input.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_open {
            self.close_search(window, cx);
        } else {
            self.open_search(window, cx);
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.search_open || !self.search_query.is_empty();
        self.search_open = false;
        self.search_query.clear();
        self.search_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.focus_handle.focus(window, cx);
        if changed {
            self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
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
        self.context_menu = None;
        self.folder_menu = None;
        self.folder_input_mode = None;
        let same_partition = self.selected_partition == target;
        let had_search = self.search_open || !self.search_query.is_empty();
        if same_partition && !had_search {
            cx.notify();
            return;
        }

        self.selected_partition = target;
        self.search_open = false;
        self.search_query.clear();
        self.search_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.selected_clip_id = None;
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.focus_handle.focus(window, cx);
        self.refresh_from_store(None, cx);
        cx.notify();
    }

    fn open_create_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.folder_menu = None;
        if self.folder_input_mode == Some(FolderInputMode::Create) {
            self.close_folder_input(window, cx);
            return;
        }
        self.search_open = false;
        self.folder_input_mode = Some(FolderInputMode::Create);
        self.folder_input.update(cx, |input, cx| {
            input.set_placeholder("New folder...", cx);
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
        let current_name = self
            .folders
            .iter()
            .find(|pill| pill.target == PartitionTarget::Folder(folder_id.clone()))
            .map(|pill| pill.name.clone())
            .unwrap_or_default();
        self.context_menu = None;
        self.folder_menu = None;
        self.search_open = false;
        self.folder_input_mode = Some(FolderInputMode::Rename(folder_id));
        self.folder_input.update(cx, |input, cx| {
            input.set_placeholder("Rename folder...", cx);
            input.set_text(current_name, window, cx);
            input.select_all_text(window, cx);
            input.focus(window, cx);
        });
        cx.notify();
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
        let Some(mode) = self.folder_input_mode.take() else {
            return;
        };
        let trimmed = raw_name.trim().to_string();
        if !trimmed.is_empty() {
            self.store.update(cx, |store, _| match mode {
                FolderInputMode::Create => {
                    store.create_folder(trimmed, TimestampMs::now());
                }
                FolderInputMode::Rename(folder_id) => {
                    store.rename_folder(&folder_id, trimmed);
                }
            });
            self.refresh_from_store(None, cx);
        }
        self.folder_input.update(cx, |input, cx| {
            input.clear(window, cx);
        });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn open_folder_menu(
        &mut self,
        folder_id: FolderId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.folder_menu = Some(FolderContextMenuState {
            folder_id,
            position,
        });
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_folder_menu(&mut self, cx: &mut Context<Self>) {
        if self.folder_menu.take().is_some() {
            cx.notify();
        }
    }

    fn handle_folder_menu_action(
        &mut self,
        action: FolderMenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.folder_menu.take() else {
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
                    self.search_open = false;
                    self.search_query.clear();
                    self.search_input.update(cx, |input, cx| {
                        input.clear(window, cx);
                    });
                    self.selected_clip_id = None;
                    self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
                }
                self.refresh_from_store(None, cx);
                cx.notify();
            }
        }
    }

    fn open_context_menu(
        &mut self,
        clip_id: ClipId,
        clip_kind: ClipKind,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.folder_menu = None;
        self.selected_clip_id = Some(clip_id.clone());
        self.context_menu = Some(ClipContextMenuState::new(clip_id, clip_kind, position));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
    }

    fn set_ai_submenu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(menu) = self.context_menu.as_mut()
            && menu.clip_kind == ClipKind::Text
            && menu.ai_submenu_open != open
        {
            menu.ai_submenu_open = open;
            cx.notify();
        }
    }

    fn copy_clip_to_clipboard(&self, clip_id: &ClipId, cx: &mut Context<Self>) -> bool {
        let Some(entry) = self.clips.iter().find(|e| &e.clip.id == clip_id) else {
            return false;
        };
        let (item, self_hash) = match entry.clip.kind {
            ClipKind::Text => (
                ClipboardItem::new_string(entry.clip.content.clone()),
                entry.clip.content_hash.clone(),
            ),
            ClipKind::Image => match self.store.read(cx).read_image_bytes(&entry.clip) {
                Ok(bytes) => {
                    let image = Image::from_bytes(ImageFormat::Png, bytes);
                    (
                        ClipboardItem::new_image(&image),
                        entry.clip.content_hash.clone(),
                    )
                }
                Err(err) => {
                    eprintln!(
                        "pastepaw-rust: failed to read image clip {}: {err}",
                        entry.clip.id.0
                    );
                    return false;
                }
            },
        };
        clipboard::mark_self_write_hash(self_hash);
        cx.write_to_clipboard(item);
        true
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

    fn paste_clip(&mut self, clip_id: &ClipId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.copy_clip_to_clipboard(clip_id, cx) {
            return;
        }
        self.selected_clip_id = Some(clip_id.clone());
        self.context_menu = None;
        self.folder_menu = None;
        self.was_active = false;
        window.remove_window();
        window_shell::restore_focus();
        paste::send_paste();
    }

    fn handle_clip_click(
        &mut self,
        clip_id: ClipId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.context_menu.take().is_some() || self.folder_menu.take().is_some() {
            cx.notify();
            return;
        }
        self.paste_clip(&clip_id, window, cx);
    }

    fn scroll_clip_into_view(&self, index: usize) {
        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            return;
        }
        let Some(item_bounds) = self.scroll_handle.bounds_for_item(index) else {
            self.scroll_handle.scroll_to_item(index);
            return;
        };
        let view_bounds = self.scroll_handle.bounds();
        let pad = px(layout::SIDE_PADDING);
        let current = self.scroll_handle.offset();
        let screen_left = item_bounds.left() + current.x;
        let screen_right = item_bounds.right() + current.x;
        let next_x = if screen_left < view_bounds.left() + pad {
            current.x + (view_bounds.left() + pad - screen_left)
        } else if screen_right > view_bounds.right() - pad {
            current.x - (screen_right - (view_bounds.right() - pad))
        } else {
            current.x
        }
        .clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let current = self.selected_clip_id.as_ref().and_then(|selected| {
            self.clips
                .iter()
                .position(|entry| &entry.clip.id == selected)
        });
        let Some(next_index) = clamped_selection_index(current, delta, self.clips.len()) else {
            return;
        };
        let next_id = self.clips[next_index].clip.id.clone();
        if self.selected_clip_id.as_ref() != Some(&next_id) {
            self.selected_clip_id = Some(next_id);
            self.scroll_clip_into_view(next_index);
            cx.notify();
        } else {
            self.scroll_clip_into_view(next_index);
        }
    }

    fn handle_menu_action(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };

        match action {
            MenuAction::Copy => {
                self.copy_clip_with_feedback(menu.clip_id, cx);
                return;
            }
            MenuAction::Delete => {
                let removed_index = self
                    .clips
                    .iter()
                    .position(|entry| entry.clip.id == menu.clip_id);
                let partition = self.selected_partition.clone();
                let clip_id = menu.clip_id;
                let deleted = self
                    .store
                    .update(cx, |store, _| store.delete_clip(&partition, &clip_id));
                match deleted {
                    Ok(true) => {
                        self.refresh_from_store(removed_index, cx);
                    }
                    Ok(false) => {}
                    Err(err) => {
                        eprintln!("pastepaw-rust: failed to delete clip {}: {err}", clip_id.0);
                    }
                }
            }
            MenuAction::AiAnalyze(preset) => {
                self.overlay = ActiveOverlay::AskAi {
                    clip_id: menu.clip_id,
                    prompt: preset.prompt().to_string(),
                    answer: None,
                    is_loading: false,
                };
            }
            MenuAction::Edit | MenuAction::Pin => {}
        }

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
                if self.context_menu.take().is_some() || self.folder_menu.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                } else if self.folder_input_mode.is_some() {
                    self.close_folder_input(window, cx);
                    cx.stop_propagation();
                } else if self.search_open || !self.search_query.is_empty() {
                    self.close_search(window, cx);
                    cx.stop_propagation();
                } else if !matches!(self.overlay, ActiveOverlay::None) {
                    self.overlay = ActiveOverlay::None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }
            "left" => {
                if self.context_menu.is_some()
                    || self.folder_menu.is_some()
                    || !matches!(self.overlay, ActiveOverlay::None)
                {
                    return;
                }
                self.move_selection(-1, cx);
                cx.stop_propagation();
            }
            "right" => {
                if self.context_menu.is_some()
                    || self.folder_menu.is_some()
                    || !matches!(self.overlay, ActiveOverlay::None)
                {
                    return;
                }
                self.move_selection(1, cx);
                cx.stop_propagation();
            }
            "enter" => {
                if self.context_menu.is_some()
                    || self.folder_menu.is_some()
                    || !matches!(self.overlay, ActiveOverlay::None)
                {
                    return;
                }
                if let Some(clip_id) = self.selected_clip_id.clone() {
                    self.paste_clip(&clip_id, window, cx);
                    cx.stop_propagation();
                }
            }
            _ => {}
        }
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed_menu = self.context_menu.take().is_some() || self.folder_menu.take().is_some();
        let delta = event.delta.pixel_delta(px(layout::SCROLL_WHEEL_LINE_PX));
        // Let GPUI's native horizontal overflow scrolling handle trackpad horizontal swipes.
        if delta.y.abs() <= delta.x.abs() || delta.y == px(0.0) {
            if closed_menu {
                cx.notify();
            }
            return;
        }

        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            if closed_menu {
                cx.notify();
            }
            return;
        }

        let current = self.scroll_handle.offset();
        let next_x = (current.x + delta.y).clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
            cx.notify();
        } else if closed_menu {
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

        let weak_control = cx.weak_entity();
        let on_control_hover =
            Arc::new(move |target: ControlHoverTarget, hovered: bool, cx: &mut gpui::App| {
                let _ = weak_control.update(cx, |this, cx| {
                    this.set_hovered(HoveredTarget::Control(target), hovered, cx);
                });
            });

        let weak_search_click = cx.weak_entity();
        let on_search_click = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_search_click.update(cx, |this, cx| {
                this.toggle_search(window, cx);
            });
        });

        let weak_search_confirm = cx.weak_entity();
        let on_search_confirm = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_search_confirm.update(cx, |this, cx| {
                let query = this.search_input.read(cx).text().to_string();
                this.submit_search(query, window, cx);
            });
        });

        let weak_search_close = cx.weak_entity();
        let on_search_close = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_search_close.update(cx, |this, cx| {
                this.close_search(window, cx);
            });
        });

        let weak_folder_click = cx.weak_entity();
        let on_folder_click = Arc::new(
            move |target: PartitionTarget, window: &mut Window, cx: &mut gpui::App| {
                let _ = weak_folder_click.update(cx, |this, cx| {
                    this.switch_partition(target, window, cx);
                });
            },
        );

        let weak_folder_ctx = cx.weak_entity();
        let on_folder_context_menu = Arc::new(
            move |folder_id: FolderId,
                  position: Point<Pixels>,
                  window: &mut Window,
                  cx: &mut gpui::App| {
                let _ = weak_folder_ctx.update(cx, |this, cx| {
                    this.open_folder_menu(folder_id, position, window, cx);
                });
            },
        );

        let weak_add_folder = cx.weak_entity();
        let on_add_folder_click = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_add_folder.update(cx, |this, cx| {
                this.open_create_folder(window, cx);
            });
        });

        let weak_folder_input_confirm = cx.weak_entity();
        let on_folder_input_confirm = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_folder_input_confirm.update(cx, |this, cx| {
                let name = this.folder_input.read(cx).text().to_string();
                this.submit_folder_input(name, window, cx);
            });
        });

        let weak_folder_input_close = cx.weak_entity();
        let on_folder_input_close = Arc::new(move |window: &mut Window, cx: &mut gpui::App| {
            let _ = weak_folder_input_close.update(cx, |this, cx| {
                this.close_folder_input(window, cx);
            });
        });

        let weak_clip = cx.weak_entity();
        let on_clip_hover = Arc::new(move |clip_id: ClipId, hovered: bool, cx: &mut gpui::App| {
            let _ = weak_clip.update(cx, |this, cx| {
                this.set_hovered(HoveredTarget::Clip(clip_id), hovered, cx);
            });
        });

        let weak_clip_click = cx.weak_entity();
        let on_clip_click = Arc::new(
            move |clip_id: ClipId, window: &mut Window, cx: &mut gpui::App| {
                let _ = weak_clip_click.update(cx, |this, cx| {
                    this.handle_clip_click(clip_id, window, cx);
                });
            },
        );

        let weak_clip_copy = cx.weak_entity();
        let on_clip_copy = Arc::new(move |clip_id: ClipId, cx: &mut gpui::App| {
            let _ = weak_clip_copy.update(cx, |this, cx| {
                this.copy_clip_with_feedback(clip_id, cx);
            });
        });

        let weak_menu_open = cx.weak_entity();
        let on_context_menu = Arc::new(
            move |clip_id: ClipId,
                  clip_kind: ClipKind,
                  position: Point<Pixels>,
                  window: &mut Window,
                  cx: &mut gpui::App| {
                let _ = weak_menu_open.update(cx, |this, cx| {
                    this.open_context_menu(clip_id, clip_kind, position, window, cx);
                });
            },
        );

        let control_bar = ControlBar {
            folders: &self.folders,
            selected_partition: &self.selected_partition,
            hovered: hovered_control,
            search_input: self.search_open.then_some(&self.search_input),
            folder_input: self.folder_input_mode.is_some().then_some(&self.folder_input),
            on_hover: on_control_hover,
            on_search_click,
            on_search_confirm,
            on_search_close,
            on_folder_click,
            on_folder_context_menu,
            on_add_folder_click,
            on_folder_input_confirm,
            on_folder_input_close,
            theme: self.theme,
        };
        let clip_list = ClipList {
            clips: &self.clips,
            selected_clip_id: self.selected_clip_id.as_ref(),
            hovered_clip_id,
            copied_clip_id: self.copied_clip_id.as_ref(),
            on_hover: on_clip_hover,
            on_click: on_clip_click,
            on_copy: on_clip_copy,
            on_context_menu,
            empty_state: self.empty_state,
            scroll_handle: &self.scroll_handle,
            theme: self.theme,
        };

        let mut panel = div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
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

        match &self.overlay {
            ActiveOverlay::None => {}
            ActiveOverlay::AskAi {
                prompt,
                answer,
                is_loading,
                ..
            } => {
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
        }

        if let Some(menu_state) = &self.context_menu {
            let weak_action = cx.weak_entity();
            let on_action = Arc::new(move |action: MenuAction, cx: &mut gpui::App| {
                let _ = weak_action.update(cx, |this, cx| {
                    this.handle_menu_action(action, cx);
                });
            });

            let weak_submenu = cx.weak_entity();
            let on_submenu_change = Arc::new(move |open: bool, cx: &mut gpui::App| {
                let _ = weak_submenu.update(cx, |this, cx| {
                    this.set_ai_submenu_open(open, cx);
                });
            });

            let weak_dismiss = cx.weak_entity();
            let on_dismiss = Arc::new(move |cx: &mut gpui::App| {
                let _ = weak_dismiss.update(cx, |this, cx| {
                    this.close_context_menu(cx);
                });
            });

            panel = panel.child(
                ClipContextMenu {
                    state: menu_state,
                    viewport: window.viewport_size(),
                    on_action,
                    on_submenu_change,
                    on_dismiss,
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        if let Some(folder_menu_state) = &self.folder_menu {
            let weak_action = cx.weak_entity();
            let on_action = Arc::new(
                move |action: FolderMenuAction, window: &mut Window, cx: &mut gpui::App| {
                    let _ = weak_action.update(cx, |this, cx| {
                        this.handle_folder_menu_action(action, window, cx);
                    });
                },
            );

            let weak_dismiss = cx.weak_entity();
            let on_dismiss = Arc::new(move |cx: &mut gpui::App| {
                let _ = weak_dismiss.update(cx, |this, cx| {
                    this.close_folder_menu(cx);
                });
            });

            panel = panel.child(
                FolderContextMenu {
                    state: folder_menu_state,
                    viewport: window.viewport_size(),
                    on_action,
                    on_dismiss,
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        window_shell::frame_panel(panel, self.theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Clip;

    fn test_entry(text: &str) -> ClipEntry {
        ClipEntry {
            clip: Clip::new_text(text.to_string(), "Code".to_string(), TimestampMs(1)),
            image_file: None,
            app_icon: icons::AppIcon::Code,
        }
    }

    #[test]
    fn clamped_selection_index_stops_at_boundaries() {
        assert_eq!(clamped_selection_index(Some(0), -1, 3), Some(0));
        assert_eq!(clamped_selection_index(Some(0), 1, 3), Some(1));
        assert_eq!(clamped_selection_index(Some(2), 1, 3), Some(2));
        assert_eq!(clamped_selection_index(Some(2), -1, 3), Some(1));
        assert_eq!(clamped_selection_index(None, 1, 3), Some(0));
        assert_eq!(clamped_selection_index(None, -1, 3), Some(2));
        assert_eq!(clamped_selection_index(Some(0), 1, 0), None);
    }

    #[test]
    fn selection_after_removal_picks_neighbor_or_none() {
        let entries = vec![test_entry("a"), test_entry("b")];
        assert_eq!(
            selection_after_removal(&entries, 0),
            Some(entries[0].clip.id.clone())
        );
        assert_eq!(
            selection_after_removal(&entries, 5),
            Some(entries[1].clip.id.clone())
        );
        assert_eq!(selection_after_removal(&[], 0), None);
    }
}
