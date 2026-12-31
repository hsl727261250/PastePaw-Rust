use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    BoxShadow, ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, Image,
    ImageFormat, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Point, ScrollEvent,
    Subscription, Window, div, prelude::*, px, rgb,
};

use crate::core::clipboard::{self, WriteOutcome};
use crate::core::file_io::image::{self as image_io, PreviewImage};
use crate::core::{
    ClipId, ClipKind, ContentHash, GroupError, GroupId, HistoryStore, MAX_GROUPS, PartitionTarget,
    TimestampMs,
};
use crate::ui::ai::AiPanel;
use crate::ui::history::clip_card::{ClipCardEvent, ClipEntry};
use crate::ui::history::clip_list::{ClipList, ClipListState, EmptyState};
use crate::ui::history::context_menu::{
    ActiveMenu, ClipContextMenu, ClipContextMenuState, ClipMenuEvent, ClipSubmenu,
    GroupContextMenu, GroupContextMenuState, GroupMenuAction, GroupMenuEvent, MenuAction,
};
use crate::ui::history::control_bar::{
    ControlBar, ControlBarEvent, ControlHoverTarget, GroupPill, SearchMode,
};
use crate::ui::history::text_input::TextInput;
use crate::ui::paste;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};
use crate::ui::window_shell;

const COPY_FEEDBACK_DURATION: Duration = Duration::from_secs(1);
const GROUP_LIMIT_HINT_DURATION: Duration = Duration::from_millis(2500);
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
enum GroupInputMode {
    Create,
    Rename(GroupId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupHint {
    DuplicateName,
    LimitReached,
}

/// Root GPUI view for the bottom clipboard history panel backed by `HistoryStore`.
pub struct MainView {
    store: Entity<HistoryStore>,
    clip_list: ClipListState,
    groups: Vec<GroupPill>,
    selected_partition: PartitionTarget,
    hovered_target: Option<HoveredTarget>,
    dragging_group_id: Option<GroupId>,
    copied_clip_id: Option<ClipId>,
    copied_feedback_generation: u64,
    menu: Option<ActiveMenu>,
    search_mode: SearchMode,
    search_query: String,
    search_input: Entity<TextInput>,
    group_input_mode: Option<GroupInputMode>,
    group_input: Entity<TextInput>,
    group_hint: Option<GroupHint>,
    group_hint_generation: u64,
    overlay: ActiveOverlay,
    theme: ThemeTokens,
    small_images: HashSet<ContentHash>,
    pending_thumbs: HashSet<ContentHash>,
    failed_thumbs: HashSet<ContentHash>,
    on_open_settings: Arc<dyn Fn() + 'static>,
    focus_handle: FocusHandle,
    was_active: bool,
    _activation_subscription: Subscription,
    _appearance_subscription: Subscription,
    _search_focus_subscription: Subscription,
    _search_blur_subscription: Subscription,
    _group_blur_subscription: Subscription,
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
        let group_placeholder = s.history_group_new_placeholder.clone();
        let search_input = cx.new(|cx| {
            let mut input = TextInput::new(search_placeholder, theme, cx);
            input.set_borderless(true);
            input
        });
        let group_input = cx.new(|cx| TextInput::new(group_placeholder, theme, cx));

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

        let weak_group_view = cx.weak_entity();
        group_input.update(cx, |input, _| {
            let on_change_view = weak_group_view.clone();
            let on_submit_view = weak_group_view.clone();
            let on_cancel_view = weak_group_view.clone();
            input.set_callbacks(
                Some(Arc::new(move |_text, _window, cx| {
                    let _ = on_change_view.update(cx, |this, cx| {
                        this.clear_group_input_error(cx);
                    });
                })),
                Some(Arc::new(move |text, window, cx| {
                    let name = text.to_string();
                    let _ = on_submit_view.update(cx, |this, cx| {
                        this.submit_group_input(name, window, cx);
                    });
                })),
                Some(Arc::new(move |window, cx| {
                    let _ = on_cancel_view.update(cx, |this, cx| {
                        this.close_group_input(window, cx);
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
                    if matches!(this.group_input_mode, Some(GroupInputMode::Rename(_))) {
                        this.group_input_mode = None;
                    }
                    this.group_hint = None;
                    this.group_hint_generation = this.group_hint_generation.wrapping_add(1);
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
                // GPUI 0.3.0 runs focus listeners during `DrawPhase::Focus`, where `cx.notify()`
                // records `dirty_views` without setting `dirty = true` or scheduling a frame.
                // Defer state updates until after the draw phase completes so the UI repaints.
                if this.search_mode == SearchMode::Confirmed {
                    let weak_view = cx.weak_entity();
                    window.defer(cx, move |window, cx| {
                        let _ = weak_view.update(cx, |this, cx| {
                            if this.search_mode == SearchMode::Confirmed
                                && this
                                    .search_input
                                    .read(cx)
                                    .focus_handle(cx)
                                    .is_focused(window)
                            {
                                this.discard_group_input(window, cx);
                                this.search_mode = SearchMode::Editing;
                                cx.notify();
                            }
                        });
                    });
                }
            });
        let _search_blur_subscription =
            cx.on_blur(&search_focus_handle, window, |this, window, cx| {
                if this.search_mode == SearchMode::Editing {
                    let weak_view = cx.weak_entity();
                    window.defer(cx, move |window, cx| {
                        let _ = weak_view.update(cx, |this, cx| {
                            if !this
                                .search_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window)
                            {
                                this.abandon_search_if_editing(false, window, cx);
                            }
                        });
                    });
                }
            });

        let group_focus_handle = group_input.read(cx).focus_handle(cx);
        let _group_blur_subscription =
            cx.on_blur(&group_focus_handle, window, |this, window, cx| {
                if this.group_input_mode.is_some() {
                    let weak_view = cx.weak_entity();
                    window.defer(cx, move |window, cx| {
                        let _ = weak_view.update(cx, |this, cx| {
                            if !this
                                .group_input
                                .read(cx)
                                .focus_handle(cx)
                                .is_focused(window)
                            {
                                this.discard_group_input(window, cx);
                            }
                        });
                    });
                }
            });

        let store_subscription = cx.observe(&store, |this, _, cx| {
            this.refresh_from_store(None, cx);
            cx.notify();
        });

        let mut view = Self {
            store,
            clip_list: ClipListState::new(),
            groups: Vec::new(),
            selected_partition: PartitionTarget::Default,
            hovered_target: None,
            dragging_group_id: None,
            copied_clip_id: None,
            copied_feedback_generation: 0,
            menu: None,
            search_mode: SearchMode::Closed,
            search_query: String::new(),
            search_input,
            group_input_mode: None,
            group_input,
            group_hint: None,
            group_hint_generation: 0,
            overlay: ActiveOverlay::None,
            theme,
            small_images: HashSet::new(),
            pending_thumbs: HashSet::new(),
            failed_thumbs: HashSet::new(),
            on_open_settings,
            focus_handle,
            was_active,
            _activation_subscription: activation_subscription,
            _appearance_subscription,
            _search_focus_subscription,
            _search_blur_subscription,
            _group_blur_subscription,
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
        self.group_input.update(cx, |input, cx| {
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

        let group_placeholder = match self.group_input_mode {
            Some(GroupInputMode::Rename(_)) => s.history_group_rename_placeholder.clone(),
            _ => s.history_group_new_placeholder.clone(),
        };
        self.group_input.update(cx, |input, cx| {
            input.set_placeholder(group_placeholder, cx);
        });

        let default_name = s.history_default_pill.to_string();
        for pill in &mut self.groups {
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
        let small_images = &mut self.small_images;
        let failed_thumbs = &mut self.failed_thumbs;
        let pending_thumbs = &self.pending_thumbs;
        let mut to_generate: Vec<ContentHash> = Vec::new();
        let mut queued_hashes: HashSet<ContentHash> = HashSet::new();

        let (paths, groups, clips_result) = self.store.update(cx, |store, _| {
            let paths = store.paths().clone();
            let clips_result = store.search(&partition, &query).map(|refs| {
                refs.into_iter()
                    .map(|clip| {
                        let image_file = if clip.kind == ClipKind::Image {
                            let hash = &clip.content_hash;
                            if small_images.contains(hash) {
                                Some(paths.image_file(hash))
                            } else if failed_thumbs.contains(hash) {
                                None
                            } else {
                                match image_io::resolve_preview_image(&paths, hash) {
                                    PreviewImage::Ready(path) => {
                                        if path == paths.image_file(hash) {
                                            small_images.insert(hash.clone());
                                        }
                                        Some(path)
                                    }
                                    PreviewImage::NeedsThumbnail => {
                                        if !pending_thumbs.contains(hash)
                                            && queued_hashes.insert(hash.clone())
                                        {
                                            to_generate.push(hash.clone());
                                        }
                                        None
                                    }
                                    PreviewImage::Unavailable => {
                                        failed_thumbs.insert(hash.clone());
                                        None
                                    }
                                }
                            }
                        } else {
                            None
                        };
                        let app_icon = icons::app_icon_for_source(&clip.source_app);
                        ClipEntry {
                            clip: clip.clone(),
                            image_file,
                            app_icon,
                        }
                    })
                    .collect::<Vec<_>>()
            });

            let mut groups = Vec::with_capacity(store.groups().len() + 1);
            groups.push(GroupPill {
                target: PartitionTarget::Default,
                name: crate::ui::i18n::strings().history_default_pill.to_string(),
                color: None,
                count: Some(store.default_clips().len()),
            });
            for group in store.groups() {
                groups.push(GroupPill {
                    target: PartitionTarget::Group(group.meta.id.clone()),
                    name: group.meta.name.clone(),
                    color: Some(group.meta.color),
                    count: group.clips().map(|list| list.len()),
                });
            }
            (paths, groups, clips_result)
        });

        self.groups = groups;
        if let Some(GroupInputMode::Rename(editing_id)) = &self.group_input_mode
            && !self
                .groups
                .iter()
                .any(|pill| matches!(&pill.target, PartitionTarget::Group(id) if id == editing_id))
        {
            self.group_input_mode = None;
            if self.group_hint == Some(GroupHint::DuplicateName) {
                self.group_hint = None;
            }
        }
        match clips_result {
            Ok(clips) => {
                let empty_state = if !self.search_query.trim().is_empty() {
                    EmptyState::Search
                } else {
                    match self.selected_partition {
                        PartitionTarget::Default => EmptyState::Default,
                        PartitionTarget::Group(_) => EmptyState::Group,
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

        if !to_generate.is_empty() {
            self.schedule_thumbnails(paths, to_generate, cx);
        }
    }

    fn schedule_thumbnails(
        &mut self,
        paths: crate::core::HistoryPaths,
        hashes: Vec<ContentHash>,
        cx: &mut Context<Self>,
    ) {
        for hash in hashes {
            self.pending_thumbs.insert(hash.clone());
            let bg_paths = paths.clone();
            let check_paths = paths.clone();
            let bg_hash = hash.clone();
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { image_io::ensure_thumbnail(&bg_paths, &bg_hash) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.pending_thumbs.remove(&hash);
                    match result {
                        Ok(path) => {
                            if path == check_paths.image_file(&hash) {
                                view.small_images.insert(hash.clone());
                            }
                            let mut updated = false;
                            for entry in &mut view.clip_list.clips {
                                if entry.clip.kind == ClipKind::Image
                                    && entry.clip.content_hash == hash
                                {
                                    entry.image_file = Some(path.clone());
                                    updated = true;
                                }
                            }
                            if updated {
                                cx.notify();
                            }
                        }
                        Err(err) => {
                            tracing::warn!(
                                hash = hash.0.get(..8).unwrap_or(&hash.0),
                                error = %err,
                                "failed to generate image thumbnail"
                            );
                            view.failed_thumbs.insert(hash);
                        }
                    }
                });
            })
            .detach();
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
        self.clear_group_hint();
        self.cancel_group_input_if_active(window, cx);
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
        self.clear_group_hint();
        self.cancel_group_input_if_active(window, cx);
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

    fn clear_group_hint(&mut self) {
        self.group_hint_generation = self.group_hint_generation.wrapping_add(1);
        self.group_hint = None;
    }

    fn clear_group_input_error(&mut self, cx: &mut Context<Self>) {
        if self.group_hint == Some(GroupHint::DuplicateName) {
            self.clear_group_hint();
            cx.notify();
        }
    }

    fn show_group_limit_hint(&mut self, cx: &mut Context<Self>) {
        self.group_hint_generation = self.group_hint_generation.wrapping_add(1);
        let generation = self.group_hint_generation;
        self.group_hint = Some(GroupHint::LimitReached);
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(GROUP_LIMIT_HINT_DURATION)
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.group_hint_generation == generation
                    && view.group_hint == Some(GroupHint::LimitReached)
                {
                    view.group_hint = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_create_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.abandon_search_if_editing(false, window, cx);
        self.cancel_group_input_if_active(window, cx);
        self.menu = None;
        if self.store.read(cx).groups().len() >= MAX_GROUPS {
            self.focus_handle.focus(window, cx);
            self.show_group_limit_hint(cx);
            return;
        }
        self.clear_group_hint();
        self.group_input_mode = Some(GroupInputMode::Create);
        let placeholder = crate::ui::i18n::strings().history_group_new_placeholder.clone();
        self.group_input.update(cx, |input, cx| {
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

    fn open_rename_group(
        &mut self,
        group_id: GroupId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.abandon_search_if_editing(false, window, cx);
        self.cancel_group_input_if_active(window, cx);
        let (current_name, base_bg): (String, Hsla) = self
            .groups
            .iter()
            .find(|pill| pill.target == PartitionTarget::Group(group_id.clone()))
            .map(|pill| {
                let bg = pill
                    .color
                    .map(|hex| rgb(hex).into())
                    .unwrap_or_else(|| self.theme.pill_all_active.into());
                (pill.name.clone(), bg)
            })
            .unwrap_or_else(|| (String::new(), self.theme.pill_all_active.into()));
        let is_active = self.selected_partition == PartitionTarget::Group(group_id.clone());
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
        self.clear_group_hint();
        self.menu = None;
        self.group_input_mode = Some(GroupInputMode::Rename(group_id));
        let placeholder = crate::ui::i18n::strings()
            .history_group_rename_placeholder
            .clone();
        self.group_input.update(cx, |input, cx| {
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

    fn discard_group_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_input_mode.take().is_some() {
            if self.group_hint == Some(GroupHint::DuplicateName) {
                self.clear_group_hint();
            }
            self.group_input.update(cx, |input, cx| {
                input.clear(window, cx);
            });
            cx.notify();
        }
    }

    fn cancel_group_input_if_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_input_mode.is_some() {
            self.close_group_input(window, cx);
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
            self.cancel_group_input_if_active(window, cx);
        } else {
            self.discard_group_input(window, cx);
        }
    }

    fn close_group_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.group_input_mode.take().is_some() {
            if self.group_hint == Some(GroupHint::DuplicateName) {
                self.clear_group_hint();
            }
            self.group_input.update(cx, |input, cx| {
                input.clear(window, cx);
            });
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    fn submit_group_input(&mut self, raw_name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.group_input_mode.clone() else {
            return;
        };
        let trimmed = raw_name.trim().to_string();
        let result = self.store.update(cx, |store, _| match &mode {
            GroupInputMode::Create => {
                let color = theme::web_safe_color_hex_for_name(&trimmed);
                store
                    .create_group(trimmed, color, TimestampMs::now())
                    .map(|_| ())
            }
            GroupInputMode::Rename(group_id) => store.rename_group(group_id, trimmed),
        });
        match result {
            Ok(()) => {
                self.group_input_mode = None;
                self.clear_group_hint();
                self.refresh_from_store(None, cx);
                self.group_input.update(cx, |input, cx| {
                    input.clear(window, cx);
                });
                self.focus_handle.focus(window, cx);
            }
            Err(GroupError::EmptyName) => {
                if matches!(mode, GroupInputMode::Create) {
                    self.group_input.update(cx, |input, cx| {
                        input.focus(window, cx);
                    });
                } else {
                    self.close_group_input(window, cx);
                }
            }
            Err(GroupError::DuplicateName) => {
                self.group_hint_generation = self.group_hint_generation.wrapping_add(1);
                self.group_hint = Some(GroupHint::DuplicateName);
                self.group_input.update(cx, |input, cx| {
                    input.focus(window, cx);
                });
            }
            Err(GroupError::LimitReached) => {
                self.group_input_mode = None;
                self.group_input.update(cx, |input, cx| {
                    input.clear(window, cx);
                });
                self.focus_handle.focus(window, cx);
                self.show_group_limit_hint(cx);
                return;
            }
            Err(GroupError::NotFound) => {
                self.close_group_input(window, cx);
                self.refresh_from_store(None, cx);
            }
        }
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    fn open_group_menu(
        &mut self,
        target: PartitionTarget,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_partition != target {
            self.switch_partition(target.clone(), window, cx);
        } else {
            self.clear_group_hint();
            self.discard_active_inputs(true, window, cx);
            self.focus_handle.focus(window, cx);
        }
        self.menu = Some(ActiveMenu::Group(GroupContextMenuState {
            target,
            position,
        }));
        cx.notify();
    }

    fn has_custom_groups(&self) -> bool {
        self.groups
            .iter()
            .any(|pill| matches!(pill.target, PartitionTarget::Group(_)))
    }

    fn open_clip_menu(
        &mut self,
        clip_id: ClipId,
        clip_kind: ClipKind,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_group_hint();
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
            ControlBarEvent::GroupClick(target) => self.switch_partition(target, window, cx),
            ControlBarEvent::GroupContextMenu(target, position) => {
                self.open_group_menu(target, position, window, cx);
            }
            ControlBarEvent::GroupDragStart(group_id) => {
                self.discard_active_inputs(true, window, cx);
                self.dragging_group_id = Some(group_id);
                cx.notify();
            }
            ControlBarEvent::GroupDrop { dragged, to_index } => {
                self.dragging_group_id = None;
                let moved = self
                    .store
                    .update(cx, |store, _| store.reorder_group(&dragged, to_index));
                if moved {
                    self.refresh_from_store(None, cx);
                }
                cx.notify();
            }
            ControlBarEvent::AddGroupClick => {
                if self.group_input_mode == Some(GroupInputMode::Create) {
                    let name = self.group_input.read(cx).text().to_string();
                    self.submit_group_input(name, window, cx);
                } else {
                    self.open_create_group(window, cx);
                }
            }
            ControlBarEvent::GroupInputClear => {
                if self.group_input.read(cx).text().trim().is_empty() {
                    self.close_group_input(window, cx);
                } else {
                    self.clear_group_input_error(cx);
                    self.group_input.update(cx, |input, cx| {
                        input.clear(window, cx);
                        input.focus(window, cx);
                    });
                }
            }
            ControlBarEvent::GroupInputConfirm => {
                let name = self.group_input.read(cx).text().to_string();
                self.submit_group_input(name, window, cx);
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
            ClipCardEvent::TogglePin(clip_id) => {
                self.discard_active_inputs(true, window, cx);
                let Some(next_pinned) = self.clip_list.find(&clip_id).map(|entry| !entry.clip.pinned)
                else {
                    return;
                };
                if self.set_clip_pinned(clip_id, next_pinned, cx) {
                    cx.notify();
                }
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
                let has_custom_groups = self.has_custom_groups();
                if let Some(ActiveMenu::Clip(menu)) = self.menu.as_mut() {
                    let next = match submenu {
                        Some(ClipSubmenu::MoveTo) if has_custom_groups => {
                            Some(ClipSubmenu::MoveTo)
                        }
                        Some(ClipSubmenu::AiAnalyze) if menu.clip_kind == ClipKind::Text => {
                            Some(ClipSubmenu::AiAnalyze)
                        }
                        _ => None,
                    };
                    if menu.open_submenu != next {
                        if next == Some(ClipSubmenu::MoveTo) {
                            menu.move_scroll_handle
                                .set_offset(gpui::point(px(0.0), px(0.0)));
                        }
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
                        self.set_clip_pinned(menu.clip_id, !menu.clip_pinned, cx);
                    }
                    MenuAction::MoveTo(target_group_id) => {
                        let removed_index = self.clip_list.index_of(&menu.clip_id);
                        let from = self.selected_partition.clone();
                        let to = PartitionTarget::Group(target_group_id.clone());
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
                                    group_id = %target_group_id.0,
                                    error = %err,
                                    "failed to move clip to group"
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

    fn handle_group_menu_event(
        &mut self,
        event: GroupMenuEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            GroupMenuEvent::Dismiss => self.close_menu(cx),
            GroupMenuEvent::Action(action) => {
                if !matches!(self.menu, Some(ActiveMenu::Group(_))) {
                    return;
                }
                let Some(ActiveMenu::Group(menu)) = self.menu.take() else {
                    return;
                };
                match action {
                    GroupMenuAction::Rename => {
                        if let PartitionTarget::Group(group_id) = menu.target {
                            self.open_rename_group(group_id, window, cx);
                        }
                    }
                    GroupMenuAction::Clear => {
                        self.clear_group_hint();
                        match self
                            .store
                            .update(cx, |store, _| store.clear_partition(&menu.target))
                        {
                            Ok(removed) if removed > 0 => {
                                if self.selected_partition == menu.target {
                                    self.clip_list.clear_selection();
                                    self.clip_list.reset_scroll();
                                }
                                self.refresh_from_store(None, cx);
                            }
                            Ok(_) => {}
                            Err(err) => {
                                tracing::error!(
                                    partition = ?menu.target,
                                    error = %err,
                                    "failed to clear partition"
                                );
                            }
                        }
                        cx.notify();
                    }
                    GroupMenuAction::Delete => {
                        if let PartitionTarget::Group(group_id) = menu.target {
                            self.clear_group_hint();
                            self.store.update(cx, |store, _| {
                                store.delete_group(&group_id);
                            });
                            if self.selected_partition == PartitionTarget::Group(group_id) {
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
    }

    fn set_clip_pinned(
        &mut self,
        clip_id: ClipId,
        next_pinned: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let partition = self.selected_partition.clone();
        let old_index = self.clip_list.index_of(&clip_id);
        let updated = self.store.update(cx, |store, _| {
            store.set_pinned(&partition, &clip_id, next_pinned, TimestampMs::now())
        });
        match updated {
            Ok(true) => {
                self.refresh_from_store(None, cx);
                // Reordering moved the card away from the pointer (or off-screen), so drop stale
                // hover state; if it stayed at the same slot, keep hover intact.
                if self.hovered_target.as_ref() == Some(&HoveredTarget::Clip(clip_id.clone()))
                    && self.clip_list.index_of(&clip_id) != old_index
                {
                    self.hovered_target = None;
                }
                true
            }
            Ok(false) => false,
            Err(err) => {
                tracing::error!(
                    clip_id = %clip_id.0,
                    error = %err,
                    "failed to update pin state for clip"
                );
                false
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
                if cx.stop_active_drag(window) {
                    self.dragging_group_id = None;
                    cx.stop_propagation();
                    cx.notify();
                } else if self.menu.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                } else if self.group_input_mode.is_some() {
                    self.close_group_input(window, cx);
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
                    || self.group_input_mode.is_some()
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

        let create_group_input = matches!(self.group_input_mode, Some(GroupInputMode::Create))
            .then_some(&self.group_input);
        let inline_rename = match &self.group_input_mode {
            Some(GroupInputMode::Rename(group_id)) => Some((group_id, &self.group_input)),
            _ => None,
        };
        if !cx.has_active_drag() {
            self.dragging_group_id = None;
        }
        let control_bar = ControlBar {
            groups: &self.groups,
            selected_partition: &self.selected_partition,
            hovered: hovered_control,
            dragging_group_id: self.dragging_group_id.as_ref(),
            search_mode: self.search_mode,
            search_input: &self.search_input,
            create_group_input,
            inline_rename,
            group_input_error: self.group_hint == Some(GroupHint::DuplicateName),
            on_event: on_control_bar_event,
            theme: self.theme,
        };
        let clip_list = ClipList {
            state: &self.clip_list,
            viewport_width: f32::from(window.viewport_size().width),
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
                    if this.group_hint == Some(GroupHint::LimitReached) {
                        this.clear_group_hint();
                        cx.notify();
                    }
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

        if let Some(hint) = self.group_hint {
            let s = crate::ui::i18n::strings();
            let message = match hint {
                GroupHint::DuplicateName => s.history_group_duplicate_name.to_string(),
                GroupHint::LimitReached => s.history_group_limit_reached(MAX_GROUPS),
            };
            let danger: Hsla = self.theme.danger.into();
            panel = panel.child(
                div()
                    .id("group-hint-pill")
                    .absolute()
                    .top(px(layout::CONTROL_BAR_HEIGHT + 4.0))
                    .right(px(layout::SIDE_PADDING))
                    .flex()
                    .items_center()
                    .px(px(12.0))
                    .py(px(5.0))
                    .rounded_full()
                    .border_1()
                    .border_color(danger.opacity(0.65))
                    .bg(self.theme.card_bg)
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(danger)
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(2.0), self.theme.shadow_soft.into())
                            .blur_radius(px(8.0)),
                    ])
                    .child(message),
            );
        }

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
                let move_groups: Vec<(GroupId, String)> = self
                    .groups
                    .iter()
                    .filter_map(|pill| match &pill.target {
                        PartitionTarget::Group(id) => Some((id.clone(), pill.name.clone())),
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
                        move_groups: &move_groups,
                        viewport: window.viewport_size(),
                        on_event,
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
            Some(ActiveMenu::Group(group_menu_state)) => {
                let weak_menu = cx.weak_entity();
                let on_event = Arc::new(
                    move |event: GroupMenuEvent, window: &mut Window, cx: &mut gpui::App| {
                        let _ = weak_menu.update(cx, |this, cx| {
                            this.handle_group_menu_event(event, window, cx);
                        });
                    },
                );
                panel = panel.child(
                    GroupContextMenu {
                        state: group_menu_state,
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
