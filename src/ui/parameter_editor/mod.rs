//! Data-driven parameter controls.
//!
//! The editor iterates the selected algorithm's specifications in declaration order.
//! Float and integer parameters use sliders, booleans use switches, choices use labelled buttons, and colors use the component picker.

use std::fmt;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::label::Label;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, Entity, EventEmitter, Hsla, Render, Rgba,
    Subscription, Window, div, px,
};

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::color::{self as color_codec, LinearRgba};
use crate::algorithms::math;
use crate::algorithms::parameter_key::ParameterKey;
use crate::algorithms::parameters::{
    ChoiceOption, ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};
use crate::app::app_state::AppState;
use crate::ui::theme::{
    ACCENT, BORDER, DANGER, PANEL_BACKGROUND, PREVIEW_BACKGROUND, SPACING_LG, SPACING_SM,
    TEXT_MUTED, TEXT_PRIMARY,
};

/// The UI control selected for one parameter kind.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterControl {
    /// A float slider with a fixed-decimal readout.
    FloatSlider {
        /// Inclusive lower bound.
        minimum: f32,
        /// Inclusive upper bound.
        maximum: f32,
        /// Slider increment.
        step: f32,
        /// Decimal places derived from the step.
        decimals: usize,
    },
    /// An integer slider.
    IntegerSlider {
        /// Inclusive lower bound.
        minimum: u32,
        /// Inclusive upper bound.
        maximum: u32,
    },
    /// A two-state switch.
    BooleanSwitch,
    /// A labelled choice selection.
    ChoiceSelector {
        /// The number of choices.
        options: usize,
    },
    /// A color picker.
    ColorPicker,
}

/// Returns the control that renders one parameter kind.
#[must_use]
pub fn control_for(specification: &ParameterSpecification) -> ParameterControl {
    match &specification.kind {
        ParameterKind::Float {
            minimum,
            maximum,
            step,
            ..
        } => ParameterControl::FloatSlider {
            minimum: *minimum,
            maximum: *maximum,
            step: *step,
            decimals: decimals_for_step(*step),
        },
        ParameterKind::Integer {
            minimum, maximum, ..
        } => ParameterControl::IntegerSlider {
            minimum: *minimum,
            maximum: *maximum,
        },
        ParameterKind::Boolean { .. } => ParameterControl::BooleanSwitch,
        ParameterKind::Choice { options, .. } => ParameterControl::ChoiceSelector {
            options: options.len(),
        },
        ParameterKind::Color { .. } => ParameterControl::ColorPicker,
    }
}

/// Derives the number of fixed decimals shown for a slider step.
#[must_use]
pub fn decimals_for_step(step: f32) -> usize {
    let text = format!("{step:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');

    trimmed
        .split_once('.')
        .map_or(0, |(_, decimals)| decimals.len())
}

/// Formats a float readout with the step-derived decimal count.
#[must_use]
pub fn format_float(value: f32, decimals: usize) -> String {
    format!("{value:.decimals$}")
}

/// Applies one edited value through the sanitizing parameter set.
///
/// Returns `false` when the key is not declared.
pub fn apply_edit(parameters: &mut ParameterSet, key: ParameterKey, value: ParameterValue) -> bool {
    parameters.set_value(key, value)
}

/// Events emitted by the parameter editor.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterEditorEvent {
    /// The user changed a parameter value.
    Changed,
}

enum Widget {
    Float {
        specification: &'static ParameterSpecification,
        slider: Entity<SliderState>,
        decimals: usize,
    },
    Integer {
        specification: &'static ParameterSpecification,
        slider: Entity<SliderState>,
    },
    Boolean {
        specification: &'static ParameterSpecification,
    },
    Choice {
        specification: &'static ParameterSpecification,
        options: &'static [ChoiceOption],
    },
    Color {
        specification: &'static ParameterSpecification,
        picker: Entity<ColorPickerState>,
    },
}

impl Widget {
    fn specification(&self) -> &'static ParameterSpecification {
        match self {
            Self::Float { specification, .. }
            | Self::Integer { specification, .. }
            | Self::Boolean { specification }
            | Self::Choice { specification, .. }
            | Self::Color { specification, .. } => specification,
        }
    }
}

/// The generic parameter pane bound to application state.
pub struct ParameterEditor {
    state: Entity<AppState>,
    built_algorithm: AlgorithmIdentifier,
    widgets: Vec<Widget>,
    subscriptions: Vec<Subscription>,
}

impl EventEmitter<ParameterEditorEvent> for ParameterEditor {}

impl fmt::Debug for ParameterEditor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ParameterEditor")
            .field("widget_count", &self.widgets.len())
            .finish_non_exhaustive()
    }
}

impl ParameterEditor {
    /// Creates an editor for the selected algorithm's parameters.
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let mut editor = Self {
            state,
            built_algorithm: AlgorithmIdentifier::new(""),
            widgets: Vec::new(),
            subscriptions: Vec::new(),
        };
        editor.rebuild(window, cx);
        editor
    }

    /// Rebuilds every control after the algorithm or specification list changes.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per parameter kind keeps the control construction readable"
    )]
    pub fn rebuild(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.widgets.clear();
        self.subscriptions.clear();

        let selected = self.state.read(cx).selected_algorithm();
        self.built_algorithm = selected;
        let Some(algorithm) = self.state.read(cx).algorithm() else {
            cx.notify();
            return;
        };
        let specifications = algorithm.parameters();
        let values = self.state.read(cx).parameters().clone();

        for specification in specifications {
            match &specification.kind {
                ParameterKind::Float {
                    minimum,
                    maximum,
                    step,
                    ..
                } => {
                    let value = values.f32(specification.key).unwrap_or(*minimum);
                    let slider = cx.new(|_| {
                        SliderState::new()
                            .min(*minimum)
                            .max(*maximum)
                            .step(*step)
                            .default_value(value)
                    });
                    let key = specification.key;
                    let subscription = cx.subscribe(
                        &slider,
                        move |editor: &mut Self,
                              _: Entity<SliderState>,
                              event: &SliderEvent,
                              cx| {
                            let value = match event {
                                SliderEvent::Change(value) | SliderEvent::Release(value) => {
                                    value.start()
                                }
                            };
                            editor.apply(key, ParameterValue::Float(value), cx);
                        },
                    );
                    self.subscriptions.push(subscription);
                    self.widgets.push(Widget::Float {
                        specification,
                        slider,
                        decimals: decimals_for_step(*step),
                    });
                }
                ParameterKind::Integer {
                    minimum, maximum, ..
                } => {
                    let value = values.u32(specification.key).unwrap_or(*minimum);
                    let slider = cx.new(|_| {
                        SliderState::new()
                            .min(math::f32_from_u32(*minimum))
                            .max(math::f32_from_u32(*maximum))
                            .step(1.0)
                            .default_value(math::f32_from_u32(value))
                    });
                    let key = specification.key;
                    let subscription = cx.subscribe(
                        &slider,
                        move |editor: &mut Self,
                              _: Entity<SliderState>,
                              event: &SliderEvent,
                              cx| {
                            let value = match event {
                                SliderEvent::Change(value) | SliderEvent::Release(value) => {
                                    value.start()
                                }
                            };
                            let rounded = math::i64_from_f32(value.round());
                            let integer = u32::try_from(rounded).unwrap_or(0);
                            editor.apply(key, ParameterValue::Integer(integer), cx);
                        },
                    );
                    self.subscriptions.push(subscription);
                    self.widgets.push(Widget::Integer {
                        specification,
                        slider,
                    });
                }
                ParameterKind::Boolean { .. } => {
                    self.widgets.push(Widget::Boolean { specification });
                }
                ParameterKind::Choice { options, .. } => {
                    self.widgets.push(Widget::Choice {
                        specification,
                        options,
                    });
                }
                ParameterKind::Color { .. } => {
                    let color = values
                        .linear_rgba(specification.key)
                        .unwrap_or(LinearRgba::opaque(0.0, 0.0, 0.0));
                    let hsla = hsla_from_linear(color);
                    let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(hsla));
                    let key = specification.key;
                    let subscription = cx.subscribe(
                        &picker,
                        move |editor: &mut Self,
                              _: Entity<ColorPickerState>,
                              event: &ColorPickerEvent,
                              cx| {
                            let ColorPickerEvent::Change(Some(hsla)) = event else {
                                return;
                            };
                            let color = linear_from_hsla(*hsla);
                            editor.apply(key, ParameterValue::Color(color), cx);
                        },
                    );
                    self.subscriptions.push(subscription);
                    self.widgets.push(Widget::Color {
                        specification,
                        picker,
                    });
                }
            }
        }

        cx.notify();
    }

    /// Writes current application values back into the slider and picker states.
    pub fn sync_from_state(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let state = self.state.read(cx).clone();

        for widget in &self.widgets {
            match widget {
                Widget::Float {
                    specification,
                    slider,
                    ..
                } => {
                    if let Some(value) = state.parameters().f32(specification.key) {
                        slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
                    }
                }
                Widget::Integer {
                    specification,
                    slider,
                } => {
                    if let Some(value) = state.parameters().u32(specification.key) {
                        slider.update(cx, |slider, cx| {
                            slider.set_value(math::f32_from_u32(value), window, cx);
                        });
                    }
                }
                Widget::Color {
                    specification,
                    picker,
                } => {
                    if let Some(color) = state.parameters().linear_rgba(specification.key) {
                        let hsla = hsla_from_linear(color);
                        picker.update(cx, |picker, cx| picker.set_value(hsla, window, cx));
                    }
                }
                Widget::Boolean { .. } | Widget::Choice { .. } => {}
            }
        }
    }

    /// Restores every declared default and rebuilds the controls.
    ///
    /// Returns `false` when the selected algorithm is missing.
    pub fn reset_parameters(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let changed = self.state.update(cx, |state, cx| {
            let changed = state.reset_parameters();
            if changed {
                cx.notify();
            }
            changed
        });
        if !changed {
            return false;
        }

        self.rebuild(window, cx);
        cx.emit(ParameterEditorEvent::Changed);
        true
    }

    fn apply(&self, key: ParameterKey, value: ParameterValue, cx: &mut Context<'_, Self>) -> bool {
        let changed = self.state.update(cx, |state, cx| {
            let changed = state.set_parameter(key, value);
            if changed {
                cx.notify();
            }
            changed
        });

        if changed {
            cx.emit(ParameterEditorEvent::Changed);
        }
        changed
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm per parameter control keeps the row construction in one place"
    )]
    fn row(&self, index: usize, context: &Context<'_, Self>) -> AnyElement {
        let Some(widget) = self.widgets.get(index) else {
            return div().into_any_element();
        };
        let specification = widget.specification();
        let state = self.state.read(context);
        let enabled = value_is_valid(state, specification);
        let key = specification.key;
        let unit = specification
            .unit
            .map_or(String::new(), |unit| format!(" {unit}"));

        let control = if enabled {
            match widget {
                Widget::Float {
                    specification,
                    slider,
                    decimals,
                } => {
                    let value = state.parameters().f32(specification.key).unwrap_or(0.0);
                    let readout = format!("{}{}", format_float(value, *decimals), unit);
                    v_flex()
                        .w_full()
                        .gap(px(2.0))
                        .child(
                            Slider::new(slider)
                                .horizontal()
                                .accessibility_label(specification.label),
                        )
                        .child(Label::new(readout).text_color(TEXT_MUTED))
                        .into_any_element()
                }
                Widget::Integer {
                    specification,
                    slider,
                } => {
                    let value = state.parameters().u32(specification.key).unwrap_or(0);
                    let readout = format!("{value}{unit}");
                    v_flex()
                        .w_full()
                        .gap(px(2.0))
                        .child(
                            Slider::new(slider)
                                .horizontal()
                                .accessibility_label(specification.label),
                        )
                        .child(Label::new(readout).text_color(TEXT_MUTED))
                        .into_any_element()
                }
                Widget::Boolean { specification } => {
                    let checked = state.parameters().bool(specification.key).unwrap_or(false);
                    let listener = context.listener(move |editor, checked: &bool, _, cx| {
                        editor.apply(key, ParameterValue::Boolean(*checked), cx);
                    });
                    h_flex()
                        .w_full()
                        .items_center()
                        .child(
                            Switch::new(ElementId::named_usize(key.as_str(), index))
                                .checked(checked)
                                .accessibility_label(specification.label)
                                .on_change(listener),
                        )
                        .into_any_element()
                }
                Widget::Choice {
                    specification: _,
                    options,
                } => {
                    let selected = state.parameters().choice(key);
                    let selected = selected.map(str::to_owned);
                    let mut buttons: Vec<AnyElement> = Vec::new();
                    for (option_index, option) in options.iter().enumerate() {
                        let chosen = selected.as_deref() == Some(option.key);
                        let listener = context.listener(move |editor, _: &ClickEvent, _, cx| {
                            editor.apply(key, ParameterValue::Choice(option_index), cx);
                        });
                        let id = ElementId::named_usize(
                            key.as_str(),
                            index.saturating_add(option_index),
                        );
                        let button = Button::new(id).label(option.label).on_click(listener);
                        let button = if chosen { button.primary() } else { button };
                        buttons.push(button.into_any_element());
                    }
                    h_flex()
                        .w_full()
                        .gap(SPACING_SM)
                        .children(buttons)
                        .into_any_element()
                }
                Widget::Color { picker, .. } => ColorPicker::new(picker)
                    .accessibility_label(specification.label)
                    .into_any_element(),
            }
        } else {
            Label::new("Value unavailable")
                .text_color(DANGER)
                .into_any_element()
        };

        v_flex()
            .id(ElementId::named_usize("parameter-row", index))
            .w_full()
            .gap(SPACING_SM)
            .p(SPACING_SM)
            .rounded(px(4.0))
            .bg(PANEL_BACKGROUND)
            .border_1()
            .border_color(if enabled { BORDER } else { DANGER })
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .child(Label::new(specification.label).text_color(TEXT_PRIMARY)),
            )
            .child(control)
            .child(Label::new(specification.description).text_color(TEXT_MUTED))
            .into_any_element()
    }
}

impl Render for ParameterEditor {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let selected = self.state.read(context).selected_algorithm();
        if selected != self.built_algorithm {
            self.rebuild(window, context);
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut group: Option<&'static str> = None;

        for index in 0..self.widgets.len() {
            let Some(widget) = self.widgets.get(index) else {
                continue;
            };
            let next_group = widget.specification().group;
            if next_group != group {
                if let Some(next_group) = next_group {
                    rows.push(
                        Label::new(next_group)
                            .text_color(TEXT_MUTED)
                            .into_any_element(),
                    );
                }
                group = next_group;
            }
            rows.push(self.row(index, context));
        }

        let reset = context.listener(|editor, _: &ClickEvent, window, cx| {
            editor.reset_parameters(window, cx);
        });

        v_flex()
            .id("parameter-editor")
            .size_full()
            .gap(SPACING_SM)
            .p(SPACING_LG)
            .overflow_y_scroll()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new("Parameters")
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(TEXT_PRIMARY),
                    )
                    .child(
                        Button::new("reset-parameters")
                            .label("Reset")
                            .on_click(reset),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(SPACING_SM)
                    .rounded(px(4.0))
                    .bg(PREVIEW_BACKGROUND)
                    .p(SPACING_SM)
                    .children(rows),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .child(Label::new("Edits sanitize immediately").text_color(ACCENT)),
            )
    }
}

fn value_is_valid(state: &AppState, specification: &ParameterSpecification) -> bool {
    match (
        &specification.kind,
        state.parameters().value(specification.key),
    ) {
        (ParameterKind::Float { .. }, Some(ParameterValue::Float(value))) => value.is_finite(),
        (ParameterKind::Integer { .. }, Some(ParameterValue::Integer(_)))
        | (ParameterKind::Boolean { .. }, Some(ParameterValue::Boolean(_)))
        | (ParameterKind::Color { .. }, Some(ParameterValue::Color(_))) => true,
        (ParameterKind::Choice { options, .. }, Some(ParameterValue::Choice(index))) => {
            *index < options.len()
        }
        _ => false,
    }
}

fn hsla_from_linear(color: LinearRgba) -> Hsla {
    Hsla::from(Rgba {
        r: color_codec::linear_to_srgb(color.r),
        g: color_codec::linear_to_srgb(color.g),
        b: color_codec::linear_to_srgb(color.b),
        a: 1.0,
    })
}

fn linear_from_hsla(color: Hsla) -> LinearRgba {
    let rgba = color.to_rgb();

    LinearRgba::opaque(
        color_codec::srgb_to_linear(rgba.r),
        color_codec::srgb_to_linear(rgba.g),
        color_codec::srgb_to_linear(rgba.b),
    )
}

#[cfg(test)]
mod tests;
