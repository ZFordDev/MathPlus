use crate::app::Calculator;
use crate::logic::{EvaluationMode, evaluate_expression, format_value};
use crate::ui::display::EXPRESSION_INPUT_ID;
use eframe::egui::{self, Event, Key};

/// Shortcuts that fired while filtering events, applied once the UI has rendered.
#[derive(Default)]
pub struct PendingShortcuts {
    pub evaluate: bool,
    pub clear: bool,
    pub operator_input: bool,
    pub show_history: bool,
}

/// Filters expression input and captures shortcuts before the field renders.
pub fn filter_events(ctx: &egui::Context, calc: &mut Calculator) -> PendingShortcuts {
    let mut pending = PendingShortcuts::default();
    let mut kept = Vec::new();
    let standard = calc.scientific_mode || calc.evaluation_mode == EvaluationMode::Standard;
    let editing =
        calc.focus_input || ctx.memory(|m| m.has_focus(egui::Id::unique(EXPRESSION_INPUT_ID)));
    // ZFordDev: I leave C and H available for function names while editing.
    let letter_shortcuts = !standard || !editing;
    pending.show_history = letter_shortcuts && ctx.input(|i| i.key_pressed(Key::H));

    for event in ctx.input(|i| i.events.clone()) {
        match event {
            Event::Text(text) if text == "=" => pending.evaluate = true,
            Event::Text(text) if letter_shortcuts && (text == "c" || text == "C") => {
                pending.clear = true;
            }
            Event::Text(ref text) | Event::Paste(ref text) => {
                // ZFordDev: I reject unsupported input as a whole to preserve the expression.
                let expression = text.trim_matches([' ', '\t']);
                if !text.is_empty() && text.chars().all(|ch| is_expression_char(ch, standard)) {
                    prepare_for_next_input(calc, expression);
                    pending.operator_input |= expression
                        .chars()
                        .any(|c| matches!(c, '+' | '-' | '*' | '/'));
                    kept.push(event);
                }
            }
            other => kept.push(other),
        }
    }

    ctx.input_mut(|i| i.events = kept);
    pending
}

fn is_expression_char(ch: char, standard: bool) -> bool {
    matches!(ch, '0'..='9' | '.' | '+' | '-' | '*' | '/' | ' ' | '\t')
        || (standard
            && (ch.is_ascii_alphabetic() || matches!(ch, '(' | ')' | ',' | '_' | '^' | '%')))
}

pub fn handle_keyboard_shortcuts(
    ctx: &egui::Context,
    calc: &mut Calculator,
    pending: PendingShortcuts,
) {
    let operator_input = pending.operator_input;
    if pending.clear {
        clear_input(&mut calc.input, &mut calc.result);
        calc.just_evaluated = false;
    }
    if pending.evaluate {
        evaluate_input(calc);
    }

    for event in ctx.input(|i| i.events.clone()) {
        match event {
            // If the input field has a selection, the TextEdit already copied
            // it during render — don't overwrite the clipboard with the result.
            Event::Copy if !calc.field_has_selection => {
                if !calc.result.is_nan() && !(calc.result == 0.0 && calc.input.is_empty()) {
                    ctx.copy_text(format_value(calc.result));
                    calc.copied_at = Some(std::time::Instant::now());
                }
            }
            Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::Enter => evaluate_input(calc),
                Key::Escape => {
                    clear_input(&mut calc.input, &mut calc.result);
                    calc.just_evaluated = false;
                }
                _ => {}
            },
            _ => {}
        }
    }

    if operator_input
        && !calc.scientific_mode
        && calc.evaluation_mode == EvaluationMode::Chained
        && let Some(operator_index) = calc
            .input
            .trim_end()
            .char_indices()
            .next_back()
            .filter(|(_, c)| matches!(c, '+' | '-' | '*' | '/'))
            .map(|(index, _)| index)
    {
        let expression = &calc.input[..operator_index];
        if let Ok(value) = evaluate_expression(expression, EvaluationMode::Chained) {
            calc.result = value;
        }
    }

    if pending.show_history {
        calc.show_history = true;
    }
}

fn evaluate_input(calc: &mut Calculator) {
    let mode = if calc.scientific_mode {
        EvaluationMode::Standard
    } else {
        calc.evaluation_mode
    };
    match evaluate_expression(&calc.input, mode) {
        Ok(val) => {
            calc.result = val;
            calc.history.add_calculation(calc.input.clone(), val);
            calc.just_evaluated = true;
        }
        Err(_) => {
            calc.result = f64::NAN;
            calc.just_evaluated = false;
        }
    }
}

fn clear_input(input: &mut String, result: &mut f64) {
    input.clear();
    *result = 0.0;
}

fn prepare_for_next_input(calc: &mut Calculator, text: &str) {
    if !calc.just_evaluated || text.is_empty() {
        return;
    }

    if !calc.scientific_mode && calc.evaluation_mode == EvaluationMode::Chained {
        match text.chars().next() {
            Some('+' | '-' | '*' | '/') => {
                calc.input = format_value(calc.result);
            }
            Some('0'..='9' | '.') => {
                calc.input.clear();
                calc.result = 0.0;
            }
            _ => {}
        }
    }
    calc.just_evaluated = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::render_display;

    fn input_frame(ctx: &egui::Context, calc: &mut Calculator, events: Vec<Event>) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let pending = filter_events(ctx, calc);
                render_display(calc, ctx, ui);
                handle_keyboard_shortcuts(ctx, calc, pending);
            },
        );
        output.textures_delta.clear();
    }

    fn key_press(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn typed_function_names_keep_their_letters_in_standard_and_scientific_modes() {
        for (evaluation_mode, scientific_mode) in [
            (EvaluationMode::Standard, false),
            (EvaluationMode::Chained, true),
        ] {
            let ctx = egui::Context::default();
            let mut calc = Calculator {
                evaluation_mode,
                scientific_mode,
                ..Default::default()
            };
            input_frame(&ctx, &mut calc, vec![]);
            input_frame(
                &ctx,
                &mut calc,
                vec![
                    Event::Text("2*".into()),
                    key_press(Key::C),
                    Event::Text("c".into()),
                    Event::Text("os".into()),
                    key_press(Key::H),
                    Event::Text("h".into()),
                    Event::Text("(0)".into()),
                    key_press(Key::Enter),
                ],
            );
            assert_eq!(calc.input, "2*cosh(0)");
            assert_eq!(calc.result, 2.0);
            assert!(!calc.show_history);

            input_frame(&ctx, &mut calc, vec![key_press(Key::Escape)]);
            input_frame(
                &ctx,
                &mut calc,
                vec![Event::Paste("sqrt(9 + 7)".into()), Event::Text("=".into())],
            );
            assert_eq!(calc.result, 4.0);

            input_frame(
                &ctx,
                &mut calc,
                vec![Event::Text(")".into()), key_press(Key::Enter)],
            );
            assert!(calc.result.is_nan());
        }
    }

    #[test]
    fn chained_rejects_a_grouped_paste_without_discarding_the_current_result() {
        let ctx = egui::Context::default();
        let mut calc = Calculator::default();
        input_frame(&ctx, &mut calc, vec![]);
        input_frame(
            &ctx,
            &mut calc,
            vec![Event::Paste("2+3*4".into()), Event::Text("=".into())],
        );
        assert_eq!(calc.result, 20.0);

        input_frame(&ctx, &mut calc, vec![Event::Paste("2*(3+4)".into())]);
        assert_eq!(calc.input, "2+3*4");
        assert_eq!(calc.result, 20.0);
        assert!(calc.just_evaluated);

        input_frame(
            &ctx,
            &mut calc,
            vec![key_press(Key::H), Event::Text("c".into())],
        );
        assert!(calc.show_history);
        assert!(calc.input.is_empty());
    }
}
