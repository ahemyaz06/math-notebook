//! Help > Sound guide: the lessons, every sound, and the quiz.
use super::*;

impl NotebookApp {
    pub(super) fn sound_guide_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::SoundGuide { lesson, lesson_on, answer, heard, played, result, quiz, quiz_result, first } = d else { return };
        let ctx = turn.ctx;
        use crate::soundguide::{LESSONS, QUIZ, guide, lesson as lesson_sound, sounds};
        let mut play: Option<crate::soundguide::Script> = None;
        let mut words: Option<String> = None;
        let list = sounds();
        let title_of = |n: &str| list.iter().find(|s| s.0 == n).map(|s| s.1).unwrap_or("");
        let pick = |n: usize| -> usize {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(7);
            t % n
        };
        egui::Modal::new(egui::Id::unique("sound-guide")).show(ctx, |ui| {
            ui.heading("Sound guide");
            egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                ui.heading("Lessons");
                let (name, ltitle, teach, ask, answers) = LESSONS[*lesson];
                if !*lesson_on {
                    let label = if *lesson > 0 { format!("Carry on with lesson {} of {}", *lesson + 1, LESSONS.len()) } else { "Start the lessons".to_string() };
                    let r = ui.button(label);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if r.clicked() {
                        *lesson_on = true;
                        *answer = Some(answers[pick(answers.len())].0);
                        *heard = None;
                        *played = false;
                        *first = true; // the Play button takes the focus (the Start button is gone)
                        result.clear();
                        words = Some(format!("Lesson {} of {}: {ltitle}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                    }
                } else {
                    ui.label(format!("Lesson {} of {}: {ltitle}. {teach}", *lesson + 1, LESSONS.len()));
                    ui.label(ask);
                    // (after a right answer the answer is taken away; Play it again plays
                    // the sound that was heard, not the first answer's)
                    let play_button = ui.button(if *played { "Play it again" } else { "Play" });
                    if play_button.clicked() {
                        let v = answer.or(*heard).unwrap_or(answers[0].0);
                        *heard = Some(v);
                        play = Some(lesson_sound(name, v));
                        *played = true;
                    }
                    // where the focus goes when the button it was on has gone
                    let mut focus_next = false;
                    if *first {
                        if answer.is_none() && *lesson + 1 < LESSONS.len() {
                            focus_next = true;
                        } else {
                            play_button.request_focus();
                        }
                        *first = false;
                    }
                    if *played && answer.is_some() {
                        ui.horizontal_wrapped(|ui| {
                            for (value, said) in answers {
                                if ui.button(*said).clicked() {
                                    let right = answer.unwrap();
                                    let right_words = answers.iter().find(|a| a.0 == right).map(|a| a.1).unwrap_or("");
                                    if *value == right {
                                        let last = *lesson == LESSONS.len() - 1;
                                        *result = format!("Right: {right_words}.{}", if last { " That was the last lesson. Test yourself, further down, plays mystery sounds; or open a graph and try it there." } else { "" });
                                        *answer = None;
                                        *first = true;
                                    } else {
                                        *result = format!("Not quite. It was: {right_words}. Play it again to hear it, or try another one.");
                                    }
                                    words = Some(result.clone());
                                }
                            }
                        });
                    }
                    if !result.is_empty() {
                        ui.label(result.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Another one").clicked() {
                            *answer = Some(answers[pick(answers.len())].0);
                            *heard = None;
                            *first = true;
                            *played = false;
                            result.clear();
                            words = Some(format!("Lesson {}, {ltitle}, another one. {ask}", *lesson + 1));
                        }
                        let next = (*lesson + 1 < LESSONS.len()).then(|| ui.button("Next lesson"));
                        if focus_next && let Some(n) = &next {
                            n.request_focus();
                        }
                        if next.is_some_and(|n| n.clicked()) {
                            *lesson += 1;
                            let (_, t, teach, ask, a) = LESSONS[*lesson];
                            *answer = Some(a[pick(a.len())].0);
                            *heard = None;
                            *first = true;
                            *played = false;
                            result.clear();
                            words = Some(format!("Lesson {} of {}: {t}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                        }
                        if *lesson > 0 && ui.button("Previous lesson").clicked() {
                            *lesson -= 1;
                            let (_, t, teach, ask, a) = LESSONS[*lesson];
                            *answer = Some(a[pick(a.len())].0);
                            *heard = None;
                            *first = true;
                            *played = false;
                            result.clear();
                            words = Some(format!("Lesson {} of {}: {t}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                        }
                    });
                }
                ui.heading("Every sound");
                ui.label("Points of interest have simple sounds in this version for now; 0.8.2.2's own sounds for them are not made yet.");
                for (n, t, w) in &list {
                    let r = ui.button(format!("Play: {t}"));
                    if r.gained_focus() {
                        words = Some(format!("Play: {t}. {w}"));
                    }
                    if r.clicked() {
                        play = Some(guide(n));
                    }
                    ui.label(*w);
                }
                ui.heading("Test yourself");
                let mystery = ui.button(if quiz.is_some() || !quiz_result.is_empty() { "Play a new mystery sound" } else { "Play a mystery sound" });
                if mystery.clicked() {
                    let n = QUIZ[pick(QUIZ.len())];
                    *quiz = Some(n);
                    play = Some(guide(n));
                    *quiz_result = "Which sound was it? Choose below, or play a new one with the same button.".into();
                    words = Some(quiz_result.clone());
                }
                if let Some(q) = *quiz {
                    ui.horizontal_wrapped(|ui| {
                        for n in QUIZ {
                            if ui.button(title_of(n)).clicked() {
                                *quiz_result = if n == q { format!("Right: {}.", title_of(q)) } else { format!("Not quite: that was {}. Play a new one when you are ready.", title_of(q)) };
                                play = Some(guide(q));
                                *quiz = None;
                                // the answer buttons go: the focus goes back to the mystery sound button
                                mystery.request_focus();
                                words = Some(quiz_result.clone());
                            }
                        }
                    });
                }
                if !quiz_result.is_empty() {
                    ui.label(quiz_result.as_str());
                }
            });
            if ui.button("Close").clicked() {
                turn.keep = false;
            }
        });
        if let Some(w) = words {
            self.say(w);
        }
        if let Some(sc) = play {
            self.play_script(sc);
        }
    }
}
