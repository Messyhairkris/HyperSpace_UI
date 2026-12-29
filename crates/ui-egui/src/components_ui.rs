//! Components in the inspector (the style guide's step 10). For a selected object: make it a
//! component, or, for a main or an instance, say so and offer what fits (an instance's reset,
//! detach and its main; a main's new instance). With nothing selected: the stack's components,
//! each with Insert.

use egui::{RichText, Ui};
use hs_doc::WidgetId;
use std::collections::BTreeMap;

use hs_doc::components::{Property, PropertyKind, component_of_main, override_count, property_value};
use hs_doc::variants::properties;
use hs_doc::{Value, Widget};
use serde_json::json;

use crate::app::EditorApp;

/// Variant values as people write them: `state=Hover, size=Large`.
fn describe(values: &BTreeMap<String, String>) -> String {
    values.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ")
}

/// What a property of the component whose main is `main` sets, in words: `words of Title`.
fn describe_property(main: &Widget, p: &Property) -> String {
    let part = main.find(p.part).map_or("a missing part", |w| w.name.as_str());
    match p.kind {
        PropertyKind::Text => format!("words of {part}"),
        PropertyKind::Image => format!("picture of {part}"),
        PropertyKind::Visible => format!("whether {part} shows"),
    }
}

/// `state=Hover, size=Large` as a map; a value alone (`Hover`) is the state's.
fn parse_values(text: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    for pair in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').map_or((hs_doc::variants::STATE, pair), |(k, v)| (k.trim(), v.trim()));
        if !k.is_empty() && !v.is_empty() {
            out.insert(k.to_string(), json!(v));
        }
    }
    out
}

/// A labelled one-line text box that keeps what is typed until it loses focus, then gives it back
/// when it differs from `current`.
pub(crate) fn text_row(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    current: &str,
    hint: &str,
    width: f32,
) -> Option<String> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).small()).on_hover_text(hint);
        let key = egui::Id::unique(salt);
        let mut buf = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| current.to_string());
        let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(width)).on_hover_text(hint);
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if buf.trim() != current {
                out = Some(buf.trim().to_string());
            }
        } else if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, buf));
        }
    });
    out
}

/// The colour the guide gives components: a violet apart from the selection's blue.
pub(crate) const COMPONENT: egui::Color32 = egui::Color32::from_rgb(0xA3, 0x7B, 0xE8);

impl EditorApp {
    /// Whether `id` is inside an instance, whose parts follow its component.
    fn in_instance(&self, id: WidgetId) -> bool {
        let st = self.session.stack();
        let path = st.find_widget(id).and_then(|(owner, _)| st.widget_path(owner, id)).unwrap_or_default();
        path.iter().any(|p| *p != id && st.find_widget(*p).is_some_and(|(_, x)| x.instance_of.is_some()))
    }

    /// The component whose main holds `id`, below its top.
    fn part_of_main(&self, id: WidgetId) -> Option<hs_doc::ComponentId> {
        let st = self.session.stack();
        st.components.iter().find(|(_, k)| k.main != id && st.find_widget(k.main).is_some_and(|(_, m)| m.find(id).is_some())).map(|(c, _)| *c)
    }

    /// What `id` has to do with components, for the title of its section; `None` for nothing.
    pub(crate) fn component_summary(&self, id: WidgetId) -> Option<String> {
        let st = self.session.stack();
        let called = |c: &hs_doc::ComponentId| st.components.get(c).map_or_else(|| "a deleted one".to_string(), |k| k.name.clone());
        let (_, w) = st.find_widget(id)?;
        if let Some(c) = component_of_main(st, id) {
            return Some(format!("{}, the main one", called(&c)));
        }
        if let Some(c) = &w.instance_of {
            return Some(format!("a copy of {}", called(c)));
        }
        if self.in_instance(id) {
            return Some("part of a copy".into());
        }
        self.part_of_main(id).map(|c| format!("part of {}", called(&c)))
    }

    /// Whether `id` can be made a component: not one already, nor a copy or a part of one.
    pub(crate) fn may_be_component(&self, id: WidgetId) -> bool {
        let st = self.session.stack();
        component_of_main(st, id).is_none() && !self.in_instance(id) && st.find_widget(id).is_some_and(|(_, w)| w.instance_of.is_none())
    }

    /// Component: what a main, a copy (an instance) or a part of one can do.
    pub(crate) fn component_section(&mut self, ui: &mut Ui, id: WidgetId) {
        let st = self.session.stack();
        let Some((_, w)) = st.find_widget(id) else { return };
        let muted = self.palette.text_muted;
        if let Some(c) = component_of_main(st, id) {
            let set = st.components.get(&c).and_then(|k| k.set.clone()).unwrap_or_default();
            let values = st.components.get(&c).map(|k| describe(&k.variant)).unwrap_or_default();
            let exposed: Vec<(String, String)> =
                st.components.get(&c).map(|k| k.properties.iter().map(|p| (p.name.clone(), describe_property(w, p))).collect()).unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.small_button("+ Instance").on_hover_text("A copy that follows this component").clicked() {
                    self.run("component.instance", json!({"component": c.0}));
                }
                if ui
                    .small_button("+ Variant")
                    .on_hover_text("A copy below, as another variant of this set: Hover, Pressed, Disabled in turn")
                    .clicked()
                {
                    self.run("component.add_variant", json!({"component": c.0}));
                }
            });
            ui.label(RichText::new("Changes here reach every instance.").small().color(muted));
            // Its set and its values there, as text: `state=Hover, size=Large`.
            let hint = "The variant set it belongs to (empty: none)";
            if let Some(text) = text_row(ui, ("variant-set", id), "Set", &set, hint, 170.0) {
                self.run("component.variant", json!({"component": c.0, "set": text}));
            }
            let hint = "Its values for the set's properties, like state=Hover, size=Large; Browse mode shows a Hover, Pressed or Disabled state";
            if let Some(text) = text_row(ui, ("variant-values", id), "Values", &values, hint, 170.0) {
                self.run("component.variant", json!({"component": c.0, "values": parse_values(&text)}));
            }
            // Its properties: named handles each instance sets.
            if exposed.is_empty() {
                ui.label(RichText::new("Properties: select a part inside it and press Expose.").small().color(muted));
            }
            for (pname, what) in exposed {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pname.as_str()).color(COMPONENT));
                    ui.label(RichText::new(what).small().color(muted));
                    if ui.small_button("×").on_hover_text("Remove the property; instances keep what they show").clicked() {
                        self.run("component.property", json!({"component": c.0, "name": pname, "remove": true}));
                    }
                });
            }
            return;
        }
        if let Some(c) = w.instance_of {
            let name = st.components.get(&c).map_or_else(|| "a deleted component".to_string(), |k| k.name.clone());
            let main = st.components.get(&c).map(|k| k.main);
            let n = override_count(w);
            // Its set's properties, each with the instance's value and the others it may take.
            let own = st.components.get(&c).map(|k| k.variant.clone()).unwrap_or_default();
            let props: Vec<(String, String, Vec<String>)> = st
                .components
                .get(&c)
                .and_then(|k| k.set.as_deref())
                .map(|set| properties(st, set))
                .unwrap_or_default()
                .into_iter()
                .map(|(p, values)| {
                    let v = own.get(&p).cloned().unwrap_or_default();
                    (p, v, values)
                })
                .collect();
            // Swap: another component in its place (Button/Primary to Button/Pressed).
            let others: Vec<(u64, String)> = st.components.iter().filter(|(k, _)| Some(**k) != Some(c)).map(|(k, v)| (k.0, v.name.clone())).collect();
            // Its component's properties with this instance's values, and the pictures it may show.
            let named: Vec<(String, PropertyKind, Value)> = st
                .components
                .get(&c)
                .map(|k| k.properties.iter().map(|p| (p.name.clone(), p.kind, property_value(st, id, &p.name).unwrap_or_default())).collect())
                .unwrap_or_default();
            let pictures: Vec<String> = if named.iter().any(|(_, k, _)| *k == PropertyKind::Image) { self.picture_names() } else { Vec::new() };
            let texts: Vec<(WidgetId, String, String)> = if !named.is_empty() {
                Vec::new()
            } else {
                let mut out = Vec::new();
                for part in &w.children {
                    part.walk(&mut |x| {
                        if x.kind == hs_doc::WidgetKind::Text {
                            out.push((x.id, x.name.clone(), x.prop("text").as_text()));
                        }
                    });
                }
                out
            };
            ui.horizontal(|ui| {
                let hint =
                    if n == 0 { "Nothing changed here".to_string() } else { format!("{n} part{} changed here", if n == 1 { "" } else { "s" }) };
                if ui.add_enabled(n > 0, egui::Button::new("Reset").small()).on_hover_text(hint).clicked() {
                    self.run("component.reset", json!({"ids": [id.0]}));
                }
                if ui.small_button("Detach").on_hover_text("An ordinary group that keeps its look and stops following").clicked() {
                    self.run("component.detach", json!({"ids": [id.0]}));
                }
                if let Some(m) = main
                    && ui.small_button("Go to main").clicked()
                {
                    self.go_to_widget(m);
                }
            });
            // Variants: pick a value and the instance becomes that variant, keeping its changes.
            for (prop, value, values) in props {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(prop.as_str()).small().color(muted));
                    egui::ComboBox::from_id_salt(("variant", id, prop.as_str())).selected_text(value.as_str()).width(150.0).show_ui(ui, |ui| {
                        for v in &values {
                            if ui.selectable_label(*v == value, v.as_str()).clicked() && *v != value {
                                self.run("component.switch", json!({"ids": [id.0], "values": {prop.as_str(): v}}));
                            }
                        }
                    });
                });
            }
            if !others.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Swap for").small().color(muted));
                    egui::ComboBox::from_id_salt(("swap", id)).selected_text(name.as_str()).width(150.0).show_ui(ui, |ui| {
                        for (k, n) in &others {
                            if ui.selectable_label(false, n).clicked() {
                                self.run("component.swap", json!({"ids": [id.0], "component": k}));
                            }
                        }
                    });
                });
            }
            // Its properties, set here: each is kept as the instance's own.
            for (pname, kind, value) in named {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pname.as_str()).small().color(muted));
                    let set = |v: serde_json::Value| json!({"ids": [id.0], "values": {pname.as_str(): v}});
                    match kind {
                        PropertyKind::Text => {
                            let key = egui::Id::unique(("instance-prop", id, pname.as_str()));
                            let mut buf = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| value.as_text());
                            let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(160.0));
                            if r.lost_focus() {
                                ui.data_mut(|d| d.remove::<String>(key));
                                if buf != value.as_text() {
                                    self.run("instance.set", set(json!(buf)));
                                }
                            } else if r.has_focus() {
                                ui.data_mut(|d| d.insert_temp(key, buf));
                            }
                        }
                        PropertyKind::Image => {
                            let shown = value.as_text();
                            let label = if shown.is_empty() { "(none)".to_string() } else { shown.clone() };
                            egui::ComboBox::from_id_salt(("instance-picture", id, pname.as_str())).selected_text(label).width(160.0).show_ui(
                                ui,
                                |ui| {
                                    for p in &pictures {
                                        if ui.selectable_label(*p == shown, p.as_str()).clicked() && *p != shown {
                                            self.run("instance.set", set(json!(p)));
                                        }
                                    }
                                    if pictures.is_empty() {
                                        ui.label(RichText::new("No pictures in this stack: File > Media… to add some").small());
                                    }
                                },
                            );
                        }
                        PropertyKind::Visible => {
                            let mut on = value.is_truthy();
                            if ui.checkbox(&mut on, "").changed() {
                                self.run("instance.set", set(json!(on)));
                            }
                        }
                    }
                });
            }
            // Without properties, its words, editable here: each change is kept as an override.
            for (part, label, text) in texts {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).small().color(muted));
                    let key = egui::Id::unique(("instance-text", part));
                    let mut buf = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or(text);
                    let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(160.0));
                    if r.lost_focus() {
                        ui.data_mut(|d| d.remove::<String>(key));
                        self.run("widget.set", json!({"id": part.0, "props": {"text": buf}}));
                    } else if r.has_focus() {
                        ui.data_mut(|d| d.insert_temp(key, buf));
                    }
                });
            }
            return;
        }
        let inside = self.in_instance(id);
        if inside && w.slot {
            ui.label(RichText::new("A slot of this instance: drag objects into it; they are this instance's own").small().color(COMPONENT));
            return;
        }
        if inside {
            ui.label(RichText::new("Part of an instance: what you change here is kept as an override").small().color(COMPONENT));
            return;
        }
        // A part of a main component: expose it as a property, or make it a slot.
        if let Some((c, k)) = self.part_of_main(id).and_then(|c| Some((c, st.components.get(&c)?))) {
            let exposed: Vec<String> = k.properties.iter().filter(|p| p.part == id).map(|p| p.name.clone()).collect();
            let (container, slot, suggested) = (w.kind.is_container(), w.slot, w.name.clone());

            if !exposed.is_empty() {
                ui.label(RichText::new(format!("Its property: {}", exposed.join(", "))).small().color(muted));
            }
            let hint = "A name instances set this part by: its words, its picture, or whether it shows";
            if let Some(name) = text_row(ui, ("expose", id), "Expose as", &suggested, hint, 150.0) {
                self.run("component.property", json!({"component": c.0, "name": name, "part": id.0}));
            }
            if ui.small_button("Expose").on_hover_text(hint).clicked() {
                self.run("component.property", json!({"component": c.0, "name": suggested, "part": id.0}));
            }
            if container {
                let mut on = slot;
                if ui
                    .checkbox(&mut on, "Slot")
                    .on_hover_text("Each instance can fill this with objects of its own; these show until it does")
                    .changed()
                {
                    self.run("widget.set", json!({"id": id.0, "slot": on}));
                }
            }
        }
    }

    /// The pictures this stack holds, by media name.
    fn picture_names(&self) -> Vec<String> {
        let picture = |n: &str| {
            let lower = n.to_ascii_lowercase();
            [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e))
        };
        self.session.file.media.keys().filter(|n| picture(n)).cloned().collect()
    }

    /// The card inspector's list of components.
    pub(crate) fn components_section(&mut self, ui: &mut Ui) {
        let list: Vec<(u64, String)> = self.session.stack().components.iter().map(|(id, c)| (id.0, c.name.clone())).collect();
        if list.is_empty() {
            ui.label(RichText::new("None yet: select an object or group and press Create component.").small().color(self.palette.text_muted));
            return;
        }
        for (id, name) in list {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name.as_str()).color(COMPONENT));
                if ui.small_button("Insert").on_hover_text("An instance on this card").clicked() {
                    self.run("component.instance", json!({"component": id}));
                }
                if ui.small_button("×").on_hover_text("Delete the component: its instances become ordinary groups").clicked() {
                    self.run("component.delete", json!({"component": id}));
                }
            });
        }
    }

    /// Shows the card holding `id` and selects it.
    pub(crate) fn go_to_widget(&mut self, id: WidgetId) {
        let st = self.session.stack();
        let card = st.cards.iter().find(|c| c.widgets.iter().any(|w| w.find(id).is_some())).map(|c| c.id);
        if let Some(card) = card {
            self.run("card.go", json!({"to": card.0}));
        }
        self.run("widget.select", json!({"ids": [id.0]}));
        self.view_request = Some(crate::viewport::ViewRequest::Selection);
    }
}
