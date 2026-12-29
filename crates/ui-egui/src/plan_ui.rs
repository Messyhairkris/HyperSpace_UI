//! The panel in the planning layer: what the card, or the object selected, is for and what should
//! happen, in plain words, for the people and the agents who make it.

use egui::{RichText, Ui};
use hs_doc::{Plan, WidgetId};
use serde_json::{Value, json};

use crate::app::EditorApp;

/// The most objects listed under a card's plan.
const LISTED: usize = 30;

impl EditorApp {
    pub(crate) fn plan_panel(&mut self, ui: &mut Ui) {
        match *self.session.selection.as_slice() {
            [] => self.card_plan(ui),
            [one] => self.object_plan(ui, one),
            ref several => {
                let n = several.len();
                self.band_heading(ui, &format!("{n} objects"));
                ui.label(RichText::new("Select one of them to write what it is for.").color(self.palette.text_muted));
            }
        }
        ui.add_space(10.0);
        let foot = "For you and for the agents that help you. None of it is in the finished app.";
        ui.label(RichText::new(foot).small().color(self.palette.text_muted));
    }

    fn object_plan(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id) else { return };
        let (name, plan) = (w.name.clone(), w.plan.clone());
        self.band_heading(ui, &format!("Plan of {name}"));
        if stack.is_mirrored(id) {
            let say = "A part of a copy: write about the whole copy, or about the component it follows.";
            ui.label(RichText::new(say).color(self.palette.text_muted));
            return;
        }
        self.plan_boxes(
            ui,
            &json!(id.0),
            &plan,
            ["What is it for?", "What should happen when it is used?"],
            ["Begins the story", "Press it: the light sweeps once, then the map slides in"],
        );
    }

    fn card_plan(&mut self, ui: &mut Ui) {
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return };
        let (name, plan) = (card.name.clone(), card.plan.clone());
        self.band_heading(ui, &format!("Plan of {name}"));
        let hints = ["The first thing people see", "The title fades in, and the sea is heard"];
        self.plan_boxes(ui, &json!("card"), &plan, ["What is this card for?", "What should happen here?"], hints);
        let objects: Vec<(WidgetId, String, Plan)> = {
            let Some(card) = self.session.stack().card(self.session.current) else { return };
            let mut all = Vec::new();
            card.widgets.iter().for_each(|w| w.walk(&mut |w| all.push((w.id, w.name.clone(), w.plan.clone(), w.master.is_none()))));
            let top = |id: WidgetId| card.widgets.iter().any(|w| w.id == id);
            all.into_iter().filter(|(id, _, plan, own)| *own && (top(*id) || !plan.is_empty())).map(|(id, name, plan, _)| (id, name, plan)).collect()
        };
        if objects.is_empty() {
            return;
        }
        ui.add_space(8.0);
        ui.label(RichText::new("On this card").strong());
        let mut go = None;
        for (id, name, plan) in objects.iter().take(LISTED) {
            let (text, colour) = match (plan.purpose.is_empty(), plan.behaviour.is_empty()) {
                (false, _) => (plan.purpose.as_str(), self.palette.text),
                (true, false) => (plan.behaviour.as_str(), self.palette.text),
                (true, true) => ("nothing written yet", self.palette.text_muted),
            };
            let line = format!("{name}: {}", text.lines().next().unwrap_or_default());
            let r = ui.add(egui::Button::new(RichText::new(line).color(colour)).frame(false).truncate());
            if r.on_hover_text("Write about it").clicked() {
                go = Some(*id);
            }
        }
        if objects.len() > LISTED {
            ui.label(RichText::new(format!("and {} more", objects.len() - LISTED)).color(self.palette.text_muted));
        }
        if let Some(id) = go {
            self.run("widget.select", json!({"ids": [id.0]}));
        }
    }

    /// The two boxes of a plan.
    fn plan_boxes(&mut self, ui: &mut Ui, target: &Value, plan: &Plan, questions: [&str; 2], hints: [&str; 2]) {
        let mut set = None;
        // The card shown is part of the name: the same box for another card is another box.
        let of = format!("{target} {}", self.session.current.0);
        for (i, (key, now)) in [("purpose", &plan.purpose), ("behaviour", &plan.behaviour)].into_iter().enumerate() {
            ui.add_space(6.0);
            ui.label(questions[i]);
            let id = egui::Id::unique(("plan", of.as_str(), key));
            if let Some(text) = Self::kept_text_like(ui, id, now.clone(), true, hints[i]) {
                set = Some((key, text));
            }
        }
        if let Some((key, text)) = set {
            self.run("plan.set", json!({"target": target, key: text}));
        }
    }
}
