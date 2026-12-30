use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, Context, Entity, FontWeight, Hsla, MouseButton,
    Pixels, Point, SpringAnimation, SpringConfig, Window, div, prelude::*, px, rgb, rgba, svg,
    white,
};

use crate::core::{GroupId, PartitionTarget};
use crate::ui::history::text_input::TextInput;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};

const HOVER_SPRING: SpringConfig = SpringConfig::new(420.0, 32.0, 1.0);
const CONTROL_BTN_SIZE: f32 = 34.0;
const PILL_CAP_SIZE: f32 = CONTROL_BTN_SIZE - 2.0;
const CLEAR_BTN_SIZE: f32 = 24.0;
const SEARCH_PILL_WIDTH: f32 = 248.0;
const GROUP_PILL_WIDTH: f32 = 218.0;

/// Lifecycle state of the inline search box and its toggle button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Closed,
    Editing,
    Confirmed,
}

/// Display model for a partition pill (`Default` or a custom `Group`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPill {
    pub target: PartitionTarget,
    pub name: String,
    pub color: Option<u32>,
    pub count: Option<usize>,
}

/// Identifies which interactive element in the control bar currently has pointer focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlHoverTarget {
    Search,
    Group(PartitionTarget),
    AddGroup,
    More,
}

/// Drag payload and floating ghost pill for reordering custom groups.
#[derive(Debug, Clone)]
pub struct DraggedGroup {
    pub group_id: GroupId,
    pub name: String,
    pub color: u32,
    pub count: Option<usize>,
    pub text_color: Hsla,
    pub count_color: Hsla,
}

impl Render for DraggedGroup {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut pill = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(20.0))
            .py(px(5.0))
            .rounded_full()
            .border_1()
            .border_color(white().opacity(0.6))
            .bg(rgb(self.color))
            .opacity(0.78)
            .whitespace_nowrap()
            .text_size(px(13.0))
            .line_height(px(18.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.text_color)
            .child(self.name.clone());
        if let Some(count) = self.count {
            pill = pill.child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(self.count_color)
                    .child(count.to_string()),
            );
        }
        pill
    }
}

/// User interactions emitted by the control bar.
#[derive(Debug, Clone)]
pub enum ControlBarEvent {
    Hover(ControlHoverTarget, bool),
    SearchClick,
    SearchInputClear,
    GroupClick(PartitionTarget),
    GroupContextMenu(GroupId, Point<Pixels>),
    GroupDragStart(GroupId),
    GroupDrop { dragged: GroupId, to_index: usize },
    AddGroupClick,
    GroupInputClear,
    GroupInputConfirm,
    MoreClick,
}

pub type ControlBarEventCallback = Arc<dyn Fn(ControlBarEvent, &mut Window, &mut App) + 'static>;

/// Light-theme control bar: inline search, colored partition pills, and group actions.
pub struct ControlBar<'a> {
    pub groups: &'a [GroupPill],
    pub selected_partition: &'a PartitionTarget,
    pub hovered: Option<&'a ControlHoverTarget>,
    pub dragging_group_id: Option<&'a GroupId>,
    pub search_mode: SearchMode,
    pub search_input: &'a Entity<TextInput>,
    pub create_group_input: Option<&'a Entity<TextInput>>,
    pub inline_rename: Option<(&'a GroupId, &'a Entity<TextInput>)>,
    pub group_input_error: bool,
    pub on_event: ControlBarEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ControlBar<'a> {
    #[allow(clippy::too_many_arguments)]
    fn render_circle_button(
        &self,
        id: &'static str,
        target: ControlHoverTarget,
        icon_bytes: &'static [u8],
        icon_color: Hsla,
        stop_mouse_down: bool,
        click_event: Option<ControlBarEvent>,
    ) -> AnyElement {
        let is_hovered = self.hovered == Some(&target);
        let on_hover = self.on_event.clone();
        let hover_target = target.clone();
        let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let base_bg: Hsla = self.theme.card_bg.into();
        let base_border: Hsla = self.theme.border.into();
        let hover_bg = theme::lerp_hsla(base_bg, icon_color, 0.12);
        let hover_border = icon_color.opacity(0.32);

        let mut btn = div()
            .id(id)
            .flex_shrink_0()
            .cursor_pointer()
            .on_hover(move |hovered, window, cx| {
                on_hover(
                    ControlBarEvent::Hover(hover_target.clone(), *hovered),
                    window,
                    cx,
                );
            });

        if stop_mouse_down {
            btn = btn.on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            });
        }

        if let Some(event) = click_event {
            let on_click = self.on_event.clone();
            btn = btn.on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_click(event.clone(), window, cx);
            });
        }

        btn.child(
            div()
                .id(format!("{id}-visual"))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .w(px(CONTROL_BTN_SIZE))
                .h(px(CONTROL_BTN_SIZE))
                .rounded_full()
                .border_1()
                .active(|style| style.bg(icon_color.opacity(0.20)).top(px(0.5)))
                .child(
                    svg()
                        .data(icon_bytes)
                        .size(px(18.0))
                        .text_color(icon_color),
                )
                .with_spring(
                    format!("{id}-spring"),
                    SpringAnimation::new(HOVER_SPRING).to(target_val),
                    move |el, t| {
                        let t_clamped = t.clamp(0.0, 1.0);
                        el.top(px(-t))
                            .bg(theme::lerp_hsla(base_bg, hover_bg, t_clamped))
                            .border_color(theme::lerp_hsla(base_border, hover_border, t_clamped))
                            .shadow(vec![
                                BoxShadow::new(
                                    px(0.0),
                                    px(2.0 * t_clamped),
                                    soft_shadow.opacity(t_clamped),
                                )
                                .blur_radius(px(6.0 * t_clamped)),
                            ])
                    },
                ),
        )
        .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_cap_button(
        &self,
        id: &'static str,
        target: ControlHoverTarget,
        icon_bytes: &'static [u8],
        icon_color: Hsla,
        stop_mouse_down: bool,
        click_event: ControlBarEvent,
    ) -> AnyElement {
        let on_hover = self.on_event.clone();
        let on_click = self.on_event.clone();
        let mut btn = div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(PILL_CAP_SIZE))
            .h(px(PILL_CAP_SIZE))
            .rounded_full()
            .cursor_pointer()
            .hover(move |style| style.bg(icon_color.opacity(0.12)))
            .active(move |style| style.bg(icon_color.opacity(0.22)))
            .on_hover(move |hovered, window, cx| {
                on_hover(ControlBarEvent::Hover(target.clone(), *hovered), window, cx);
            })
            .on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_click(click_event.clone(), window, cx);
            });

        if stop_mouse_down {
            btn = btn.on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            });
        }

        btn.child(
            svg()
                .data(icon_bytes)
                .size(px(18.0))
                .text_color(icon_color),
        )
        .into_any_element()
    }

    fn render_clear_button(
        &self,
        id: &'static str,
        clear_event: ControlBarEvent,
    ) -> AnyElement {
        let hover_bg: Hsla = self.theme.border.into();
        let on_click = self.on_event.clone();
        div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(CLEAR_BTN_SIZE))
            .h(px(CLEAR_BTN_SIZE))
            .rounded_full()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_click(clear_event.clone(), window, cx);
            })
            .child(
                svg()
                    .data(icons::CLOSE)
                    .size(px(14.0))
                    .text_color(self.theme.text_muted),
            )
            .into_any_element()
    }

    pub fn render_element(self) -> AnyElement {
        let mut pills = div()
            .id("group-pills-scroll")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(0.0))
            .overflow_x_scroll()
            .overflow_y_hidden()
            .py(px(1.0))
            .px(px(2.0));

        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let strong_shadow: Hsla = self.theme.shadow_strong.into();
        let drag_accent: Hsla = self.theme.accent.into();
        let can_reorder = self.groups.len() > 2;

        for (index, pill) in self.groups.iter().enumerate() {
            let is_active = self.selected_partition == &pill.target;
            let inline_rename_input = match (&pill.target, self.inline_rename) {
                (PartitionTarget::Group(id), Some((editing_id, input))) if id == editing_id => {
                    Some(input)
                }
                _ => None,
            };
            let is_editing = inline_rename_input.is_some();
            let target = ControlHoverTarget::Group(pill.target.clone());
            let is_hovered = !is_editing && self.hovered == Some(&target);
            let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
            let on_hover = self.on_event.clone();
            let on_click = self.on_event.clone();
            let click_target = pill.target.clone();
            let is_default = matches!(pill.target, PartitionTarget::Default);

            let base_bg: Hsla = match pill.color {
                Some(hex) => rgb(hex).into(),
                None => self.theme.pill_all_active.into(),
            };
            let is_light_pill = !is_default && theme::is_light_background(base_bg);
            let pill_text_color = if is_light_pill {
                self.theme.header_ink
            } else {
                self.theme.pill_text
            };
            let count_color = if is_light_pill {
                rgba(0x00000099)
            } else {
                rgba(0xffffffbf)
            };
            let hover_bg = if is_light_pill {
                Hsla {
                    l: (base_bg.l - 0.06).max(0.08),
                    ..base_bg
                }
            } else {
                Hsla {
                    l: (base_bg.l + if is_default { 0.08 } else { 0.05 }).min(0.92),
                    ..base_bg
                }
            };
            let active_ring_color: Hsla = if is_default {
                self.theme.pill_all_ring.into()
            } else {
                base_bg.opacity(0.5)
            };
            let light_border = Hsla {
                l: (base_bg.l + 0.16).min(0.95),
                ..base_bg
            };
            let base_border: Hsla = if is_editing {
                if self.group_input_error {
                    self.theme.danger.into()
                } else if is_light_pill {
                    self.theme.header_ink.opacity(0.45).into()
                } else {
                    white().opacity(0.85)
                }
            } else if is_active {
                white().opacity(0.0)
            } else if is_default {
                self.theme.pill_all_ring.into()
            } else {
                white().opacity(0.0)
            };
            let hover_border = if is_active {
                white().opacity(0.0)
            } else if is_default {
                light_border
            } else {
                white().opacity(0.85)
            };

            let mut button = div()
                .id(("group-pill-visual", index))
                .flex()
                .items_center()
                .gap(px(6.0))
                .pl(px(20.0))
                .pr(px(if is_editing { 10.0 } else { 20.0 }))
                .py(px(5.0))
                .rounded_full()
                .border_1()
                .whitespace_nowrap()
                .text_size(px(13.0))
                .line_height(px(18.0))
                .text_color(pill_text_color)
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                });

            if let Some(rename_input) = inline_rename_input {
                let focus_input = rename_input.clone();
                let on_confirm = self.on_event.clone();
                let confirm_hover_bg = if is_light_pill {
                    rgba(0x0000001a)
                } else {
                    rgba(0xffffff2e)
                };
                let confirm_active_bg = if is_light_pill {
                    rgba(0x00000029)
                } else {
                    rgba(0xffffff42)
                };
                button = button
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        focus_input.update(cx, |input, cx| {
                            input.focus(window, cx);
                        });
                    })
                    .child(rename_input.clone())
                    .child(
                        div()
                            .id("btn-inline-rename-confirm")
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(move |style| style.bg(confirm_hover_bg))
                            .active(move |style| style.bg(confirm_active_bg))
                            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(move |_event, window, cx| {
                                cx.stop_propagation();
                                on_confirm(ControlBarEvent::GroupInputConfirm, window, cx);
                            })
                            .child(
                                svg()
                                    .data(icons::CHECK)
                                    .size(px(14.0))
                                    .text_color(pill_text_color),
                            ),
                    );
            } else {
                button = button.child(pill.name.clone());

                if let Some(count) = pill.count {
                    button = button.child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(count_color)
                            .child(count.to_string()),
                    );
                }
            }

            let animated_button = button.with_spring(
                ("group-pill-spring", index),
                SpringAnimation::new(HOVER_SPRING).to(target_val),
                move |el, t| {
                    let t_clamped = t.clamp(0.0, 1.0);
                    let shadow_color = theme::lerp_hsla(soft_shadow, strong_shadow, t_clamped);
                    let el = el
                        .bg(theme::lerp_hsla(base_bg, hover_bg, t_clamped))
                        .border_color(theme::lerp_hsla(base_border, hover_border, t_clamped));
                    if is_active {
                        el
                    } else {
                        el.shadow(vec![
                            BoxShadow::new(px(0.0), px(1.0 + 3.0 * t_clamped), shadow_color)
                                .blur_radius(px(3.0 + 7.0 * t_clamped)),
                            BoxShadow::new(
                                px(0.0),
                                px(0.0),
                                base_bg.opacity(0.32 * t_clamped),
                            )
                            .blur_radius(px(6.0 * t_clamped)),
                        ])
                    }
                },
            );

            let is_dragging = matches!(
                &pill.target,
                PartitionTarget::Group(id) if self.dragging_group_id == Some(id)
            );
            // Use a concentric rounded_full border wrapper instead of BoxShadow spread_radius,
            // because GPUI's spread_radius dilates bounds without increasing corner_radii.
            let mut pill_frame = div()
                .id(("group-pill-frame", index))
                .relative()
                .flex()
                .rounded_full()
                .border(px(1.5))
                .border_color(if is_active {
                    active_ring_color
                } else {
                    white().opacity(0.0)
                });
            if is_dragging {
                pill_frame = pill_frame.opacity(0.4);
            }
            if !is_editing {
                pill_frame = pill_frame
                    .cursor_pointer()
                    .active(|style| style.top(px(0.5)).opacity(0.92))
                    .on_click(move |_event, window, cx| {
                        cx.stop_propagation();
                        on_click(ControlBarEvent::GroupClick(click_target.clone()), window, cx);
                    });
                if can_reorder
                    && let (PartitionTarget::Group(group_id), Some(color)) =
                        (&pill.target, pill.color)
                {
                    let dragged = DraggedGroup {
                        group_id: group_id.clone(),
                        name: pill.name.clone(),
                        color,
                        count: pill.count,
                        text_color: pill_text_color.into(),
                        count_color: count_color.into(),
                    };
                    let drop_target_id = group_id.clone();
                    let to_index = index - 1;
                    let on_drag_start = self.on_event.clone();
                    let on_drop = self.on_event.clone();
                    pill_frame = pill_frame
                        .on_drag(dragged, move |value, _offset, window, cx| {
                            on_drag_start(
                                ControlBarEvent::GroupDragStart(value.group_id.clone()),
                                window,
                                cx,
                            );
                            cx.new(|_| value.clone())
                        })
                        .can_drop(move |value, _window, _cx| {
                            value
                                .downcast_ref::<DraggedGroup>()
                                .is_some_and(|d| d.group_id != drop_target_id)
                        })
                        .drag_over::<DraggedGroup>(move |style, _dragged, _window, _cx| {
                            style.border_color(drag_accent)
                        })
                        .on_drop(move |dragged: &DraggedGroup, window, cx| {
                            on_drop(
                                ControlBarEvent::GroupDrop {
                                    dragged: dragged.group_id.clone(),
                                    to_index,
                                },
                                window,
                                cx,
                            );
                        });
                }
            }
            let pill_frame = pill_frame.child(animated_button);

            let mut slot = div()
                .id(("group-pill-slot", index))
                .relative()
                .flex_shrink_0()
                .px(px(2.0))
                .py(px(4.0))
                .on_hover(move |hovered, window, cx| {
                    on_hover(ControlBarEvent::Hover(target.clone(), *hovered), window, cx);
                });

            if is_active {
                slot = slot.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(10.0))
                        .right(px(10.0))
                        .h(px(2.0))
                        .rounded_t(px(2.0))
                        .bg(active_ring_color),
                );
            }

            if let PartitionTarget::Group(group_id) = &pill.target {
                let on_context_menu = self.on_event.clone();
                let ctx_group_id = group_id.clone();
                slot = slot.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    on_context_menu(
                        ControlBarEvent::GroupContextMenu(ctx_group_id.clone(), event.position),
                        window,
                        cx,
                    );
                });
            }

            pills = pills.child(slot.child(pill_frame));
        }

        let icon_color: Hsla = self.theme.text_primary.into();
        let accent: Hsla = self.theme.accent.into();
        let default_border: Hsla = self.theme.border.into();

        let is_search_open = self.search_mode != SearchMode::Closed;
        let is_search_editing = self.search_mode == SearchMode::Editing;
        let is_search_hovered = !is_search_open && self.hovered == Some(&ControlHoverTarget::Search);
        let search_border = if is_search_editing {
            accent.opacity(0.75)
        } else if is_search_hovered {
            icon_color.opacity(0.32)
        } else {
            default_border
        };
        let search_icon = match self.search_mode {
            SearchMode::Closed => icons::SEARCH,
            SearchMode::Editing => icons::CHECK,
            SearchMode::Confirmed => icons::CLOSE,
        };
        let mut search_inner = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .w(px(SEARCH_PILL_WIDTH - CONTROL_BTN_SIZE))
            .h_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pl(px(2.0))
                    .pr(px(if is_search_editing { 2.0 } else { 12.0 }))
                    .child(self.search_input.clone()),
            );
        if is_search_editing {
            search_inner = search_inner.child(
                div().flex_shrink_0().pr(px(5.0)).child(self.render_clear_button(
                    "btn-search-clear",
                    ControlBarEvent::SearchInputClear,
                )),
            );
        }
        let mut search_box = div()
            .id("search-input-box")
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(CONTROL_BTN_SIZE))
            .rounded_full()
            .border_1()
            .border_color(search_border)
            .bg(self.theme.card_bg)
            .overflow_hidden()
            .child(self.render_cap_button(
                "btn-search",
                ControlHoverTarget::Search,
                search_icon,
                icon_color,
                is_search_editing,
                ControlBarEvent::SearchClick,
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .justify_start()
                    .overflow_hidden()
                    .child(search_inner),
            );
        if is_search_open {
            search_box = search_box.on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            });
        }
        let search_area = search_box
            .with_spring(
                "search-pill-expand",
                SpringAnimation::new(HOVER_SPRING).to(if is_search_open {
                    SEARCH_PILL_WIDTH
                } else {
                    CONTROL_BTN_SIZE
                }),
                |el, w| el.w(px(w.max(CONTROL_BTN_SIZE))),
            )
            .into_any_element();

        let is_creating_group = self.create_group_input.is_some();
        let is_add_hovered =
            !is_creating_group && self.hovered == Some(&ControlHoverTarget::AddGroup);
        let group_border = if is_creating_group && self.group_input_error {
            self.theme.danger.into()
        } else if is_creating_group {
            accent.opacity(0.75)
        } else if is_add_hovered {
            icon_color.opacity(0.32)
        } else {
            default_border
        };
        let mut group_inner_slot = div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_end()
            .overflow_hidden();
        if let Some(group_input) = self.create_group_input {
            group_inner_slot = group_inner_slot.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .w(px(GROUP_PILL_WIDTH - CONTROL_BTN_SIZE))
                    .h_full()
                    .child(
                        div().flex_shrink_0().pl(px(5.0)).child(self.render_clear_button(
                            "btn-group-clear",
                            ControlBarEvent::GroupInputClear,
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .px(px(2.0))
                            .child(group_input.clone()),
                    ),
            );
        }
        let mut group_box = div()
            .id("group-input-box")
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(CONTROL_BTN_SIZE))
            .rounded_full()
            .border_1()
            .border_color(group_border)
            .bg(self.theme.card_bg)
            .overflow_hidden()
            .child(group_inner_slot)
            .child(self.render_cap_button(
                "btn-add-group",
                ControlHoverTarget::AddGroup,
                if is_creating_group {
                    icons::CHECK
                } else {
                    icons::PLUS
                },
                icon_color,
                is_creating_group,
                ControlBarEvent::AddGroupClick,
            ));
        if is_creating_group {
            group_box = group_box.on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            });
        }
        let add_group_area = group_box
            .with_spring(
                "group-pill-expand",
                SpringAnimation::new(HOVER_SPRING).to(if is_creating_group {
                    GROUP_PILL_WIDTH
                } else {
                    CONTROL_BTN_SIZE
                }),
                |el, w| el.w(px(w.max(CONTROL_BTN_SIZE))),
            )
            .into_any_element();

        let more_btn = self.render_circle_button(
            "btn-more",
            ControlHoverTarget::More,
            icons::MORE_HORIZONTAL,
            icon_color,
            false,
            Some(ControlBarEvent::MoreClick),
        );

        div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(10.0))
            .px(px(layout::SIDE_PADDING))
            .child(search_area)
            .child(pills)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(add_group_area)
                    .child(more_btn),
            )
            .into_any_element()
    }
}
