//! The view of parts as elements: the stage, and the list beside it.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Render, SharedString, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use serde_json::json;

use super::answers::{Joint, Mass, Part, Spot};
use super::{KINDS, PartsView, Place, SIDE, UNITS, ground, is_step};
use crate::motion;
use crate::results::number;

/// The most parts and joints in the list. Others are counted.
const MOST: usize = 200;

/// A mass in words.
fn weight(own: Mass) -> String {
    if own.mass < 1.0 {
        format!("{} g", number(own.mass * 1e3))
    } else {
        format!("{} kg", number(own.mass))
    }
}

/// A place in millimetres.
fn millimetres(own: [f64; 3]) -> String {
    let [x, y, z] = own.map(|own| {
        // A place that rounding has moved a little beside zero is at zero.
        let own = own * 1e3;
        number(if own.abs() < 1e-6 { 0.0 } else { own })
    });
    format!("({x}, {y}, {z}) mm")
}

fn direction(own: [f64; 3]) -> String {
    let [x, y, z] = own.map(|own| number(if own.abs() < 1e-6 { 0.0 } else { own }));
    format!("({x}, {y}, {z})")
}

/// What a feature is called in the list.
fn title(feature: &str) -> &'static str {
    match feature {
        "axis" => "Axis",
        "circle" => "Circle",
        "edge" => "Edge",
        "corner" => "Corner",
        _ => "Face",
    }
}

impl PartsView {
    fn note(text: impl Into<SharedString>, cx: &Context<Self>) -> AnyElement {
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text.into())
            .into_any_element()
    }

    fn head(text: &'static str) -> impl IntoElement {
        div().pt_2().font_weight(FontWeight::SEMIBOLD).child(text)
    }

    /// The file with the others that were opened, and the way back to the diagram.
    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let files: Vec<String> = self.shapes.parts().map(str::to_owned).collect();
        let (view, now) = (cx.weak_entity(), self.path.clone());
        let file = Button::new("cad-file").ghost().small().label(now.clone());
        let file = if files.len() > 1 {
            file.dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    files.iter().fold(menu, |menu, own| {
                        let (view, path) = (view.clone(), own.clone());
                        let item = PopupMenuItem::new(own.clone()).checked(*own == now);
                        menu.item(item.on_click(move |_, window, cx| {
                            let _ = view.update(cx, |own, cx| own.show(path.clone(), window, cx));
                        }))
                    })
                })
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(now)
                .into_any_element()
        };
        h_flex().gap_2().child(div().flex_1().min_w_0().child(file)).child(
            Button::new("cad-close")
                .small()
                .label("Close")
                .tooltip("Back to the diagram")
                .on_click(cx.listener(|own, _, _, cx| own.close(cx))),
        )
    }

    /// What can be done with a file that no text names.
    fn acts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.naming.is_some() || self.answer.is_none() || self.newer.is_some() {
            return None;
        }
        let busy = self.doing.is_some();
        let older = self.older(cx);
        // One of the buttons is what somebody wants most likely.
        let is_new = older.is_empty();
        let mut all = v_flex().gap_2();
        for own in older {
            let label = format!("Compare with {own} of the model");
            all = all.child(
                Button::new(SharedString::from(format!("compare-{own}")))
                    .small()
                    .primary()
                    .label(label)
                    .tooltip(
                        "Shows what this file changes, before it comes in place of the old one",
                    )
                    .disabled(busy)
                    .on_click(cx.listener(move |view, _, _, cx| view.compare(own.clone(), cx))),
            );
        }
        let all = all
            .child(
                Button::new("write")
                    .small()
                    .when(is_new, ButtonVariants::primary)
                    .label("Make a new model of it")
                    .tooltip("Writes a mechanism with a body for each part into a new model")
                    .disabled(busy)
                    .on_click(cx.listener(|own, _, _, cx| own.write(false, cx))),
            )
            .child(
                Button::new("add")
                    .small()
                    .label("Add it to this model")
                    .tooltip("Writes the mechanism into a file of its own of the present model")
                    .disabled(busy)
                    .on_click(cx.listener(|own, _, _, cx| own.write(true, cx))),
            );
        let all = if self.is_own {
            all.child(Self::note("No text of the model names this file.", cx)).child(
                Button::new("remove")
                    .small()
                    .label("Remove it from the model")
                    .disabled(busy)
                    .on_click(cx.listener(|own, _, _, cx| own.remove(cx))),
            )
        } else {
            all
        };
        Some(all.into_any_element())
    }

    /// What a newer file changes, before somebody decides.
    fn changes(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let newer = self.newer.as_ref()?;
        let same = newer.changes.is_empty();
        let text = if newer.old == newer.new {
            "The text stays as it is. Only the shapes and masses are those of the new file."
        } else {
            "The text gets these changes as one step, which undo takes back."
        };
        let list = newer.changes.iter().map(|own| div().child(own.clone()));
        Some(
            v_flex()
                .gap_1()
                .p_2()
                .border_1()
                .border_color(cx.theme().ring)
                .rounded(cx.theme().radius)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("In place of {}", newer.path)),
                )
                .children(list)
                .when(same, |own| own.child("Bodies and joints are the same."))
                .child(Self::note(text, cx))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("take-newer")
                                .small()
                                .primary()
                                .label("Take the new file")
                                .on_click(cx.listener(|own, _, _, cx| own.update(cx))),
                        )
                        .child(
                            Button::new("keep-older").small().label("Keep the old one").on_click(
                                cx.listener(|own, _, _, cx| {
                                    own.newer = None;
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The density of all parts, and the unit of a file that does not say it.
    fn matter_fields(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let row = |title: &'static str| {
            h_flex().gap_2().child(div().w(px(72.0)).flex_none().child(title))
        };
        let (view, now) = (cx.weak_entity(), self.unit);
        let units = (!is_step(&self.path) && self.naming.is_none()).then(|| {
            row("Unit").child(
                Button::new("unit")
                    .small()
                    .label(UNITS[now].0)
                    .dropdown_caret(true)
                    .tooltip("The unit of the numbers in the file, which does not say it")
                    .dropdown_menu(move |menu, _, _| {
                        UNITS.iter().enumerate().fold(menu, |menu, (number, own)| {
                            let view = view.clone();
                            let item = PopupMenuItem::new(own.0).checked(number == now);
                            menu.item(item.on_click(move |_, _, cx| {
                                let _ = view.update(cx, |own, cx| {
                                    own.unit = number;
                                    own.load(cx);
                                    own.draw(cx);
                                });
                            }))
                        })
                    }),
            )
        });
        let danger = cx.theme().danger;
        let text = if self.naming.is_some() {
            "The model has its densities in its text. This one is for the list here, and for parts \
             that a newer file adds."
        } else {
            "Of all parts without a mass of their own."
        };
        v_flex()
            .gap_1()
            .child(row("Density").child(
                div().flex_1().child(Input::new(&self.density).small().aria_label("Density")),
            ))
            .child(Self::note(text, cx))
            .children(units)
            .children(self.wrong.clone().map(|own| div().text_color(danger).child(own)))
    }

    fn part(&self, own: &Part, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = own.bodies.len();
        let name =
            if count > 1 { format!("{} ({count} times)", own.name) } else { own.name.clone() };
        let text = match (&own.mass, &own.problem, own.centre) {
            (_, Some(why), _) => super::reason(why),
            (Some(mass), _, Some(centre)) => {
                format!("{}, centre {}", weight(*mass), millimetres(centre))
            }
            (None, _, Some(centre)) => {
                let volume = own.volume.unwrap_or_default() * 1e6;
                format!("{} cm^3, centre {}", number(volume), millimetres(centre))
            }
            _ => String::new(),
        };
        let field = self.masses.get(&own.name);
        let part = own.name.clone();
        // The text says it already once there is one.
        let free = self.naming.is_none();
        v_flex()
            .child(h_flex().gap_2().child(div().flex_1().min_w_0().truncate().child(name)).when(
                free && field.is_none(),
                |row| {
                    row.child(
                        Button::new(SharedString::from(format!("mass-{part}")))
                            .ghost()
                            .xsmall()
                            .label("Mass")
                            .tooltip("Gives this part a mass or a density of its own")
                            .on_click(cx.listener(move |own, _, window, cx| {
                                own.weigh(&part, window, cx);
                            })),
                    )
                },
            ))
            .child(Self::note(text, cx))
            .children(field.filter(|_| free).map(|field| {
                let title = format!("Mass or density of {}", own.name);
                Input::new(field).small().aria_label(title)
            }))
    }

    fn kinds_of(
        &self,
        number: usize,
        joint: &Joint,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let now = self.kinds.get(&number).unwrap_or(&joint.kind).clone();
        let mut all = vec![joint.kind.clone()];
        all.extend(joint.others.iter().cloned());
        let view = cx.weak_entity();
        Button::new(("kind", number))
            .xsmall()
            .label(now.clone())
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                all.iter().fold(menu, |menu, kind| {
                    let (view, own) = (view.clone(), kind.clone());
                    let item = PopupMenuItem::new(kind.clone()).checked(*kind == now);
                    menu.item(item.on_click(move |_, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.kinds.insert(number, own.clone());
                            cx.notify();
                        });
                    }))
                })
            })
    }

    fn joint(&self, number: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let own = self.joints()[number].clone();
        let is_looked = self.looked == Some(number);
        let (line, hover) = (cx.theme().border, cx.theme().list_hover);
        let (accent, busy) = (cx.theme().ring, self.doing.is_some());
        let [first, second] = &own.bodies;
        let clear = if own.clear { "clear" } else { "look at it" };
        let state = format!("Confidence {}, {clear}", own.confidence);
        let can = self.naming.is_some() && self.open.is_some();
        v_flex()
            .gap_1()
            .pl_2()
            .border_l_2()
            .border_color(if is_looked { accent } else { line })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .id(("joint", number))
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .hover(|own| own.bg(hover))
                            .child(format!("{first} and {second}"))
                            .on_click(cx.listener(move |own, _, _, cx| {
                                own.looked = (own.looked != Some(number)).then_some(number);
                                cx.notify();
                            })),
                    )
                    .child(self.kinds_of(number, &own, cx)),
            )
            .child(Self::note(format!("{state}: {}", own.reason), cx))
            .when(can, |all| {
                all.child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(("accept", number))
                                .xsmall()
                                .primary()
                                .label("Accept")
                                .disabled(busy)
                                .on_click(
                                    cx.listener(move |own, _, _, cx| own.accept_one(number, cx)),
                                ),
                        )
                        .child(Button::new(("refuse", number)).xsmall().label("Refuse").on_click(
                            cx.listener(move |own, _, _, cx| {
                                own.refused.insert(number);
                                own.looked = own.looked.filter(|own| *own != number);
                                cx.notify();
                            }),
                        )),
                )
            })
    }

    /// The body that stands still, from which the others are counted.
    fn bases(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bodies = self.answer.iter().flat_map(|own| &own.bodies);
        let all: Vec<String> = bodies.map(|own| own.name.clone()).collect();
        let (view, now) = (cx.weak_entity(), self.still().unwrap_or_default().to_owned());
        h_flex().gap_2().child(div().flex_none().child("Stands still")).child(
            Button::new("base")
                .xsmall()
                .label(now.clone())
                .dropdown_caret(true)
                .tooltip(
                    "The body from which the others are reached. It is fixed or already joined",
                )
                .dropdown_menu(move |menu, _, _| {
                    let menu = menu.scrollable(true).max_h(px(300.0));
                    all.iter().fold(menu, |menu, own| {
                        let (view, base) = (view.clone(), own.clone());
                        let item = PopupMenuItem::new(own.clone()).checked(*own == now);
                        menu.item(item.on_click(move |_, _, cx| {
                            let _ = view.update(cx, |view, cx| {
                                view.base = Some(base.clone());
                                cx.notify();
                            });
                        }))
                    })
                }),
        )
    }

    fn proposals(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.joints().is_empty() {
            return None;
        }
        let offered = self.offered();
        let is_text = self.naming.is_some();
        let clear: Vec<usize> =
            offered.iter().copied().filter(|own| self.joints()[*own].clear).collect();
        let mut all = v_flex().gap_2().child(Self::head("Joints that the shapes suggest"));
        if !is_text {
            all = all
                .child(Self::note("Make a model of the file first. Then you can accept them.", cx));
        } else if offered.is_empty() && self.open.is_some() {
            all = all.child(Self::note("Nothing is left to decide.", cx));
        } else {
            all = all.child(self.bases(cx));
        }
        if is_text && !clear.is_empty() && self.open.is_some() {
            let label = format!("Accept all clear ones ({})", clear.len());
            all = all.child(
                Button::new("accept-clear")
                    .small()
                    .primary()
                    .label(label)
                    .tooltip("Those with high confidence and without another possibility")
                    .disabled(self.doing.is_some())
                    .on_click(cx.listener(move |own, _, _, cx| {
                        let kind = |joint: &usize| match own.kinds.get(joint) {
                            Some(kind) => json!({"joint": joint, "kind": kind}),
                            None => json!({"joint": joint}),
                        };
                        let joints: Vec<_> = clear.iter().map(kind).collect();
                        own.accept(json!({"joints": joints}), cx);
                    })),
            );
        }
        let rows: Vec<_> =
            offered.iter().take(MOST).map(|own| self.joint(*own, cx).into_any_element()).collect();
        let refused = self.refused.len();
        let more = offered.len().saturating_sub(MOST);
        Some(
            all.children(rows)
                .when(more > 0, |own| own.child(Self::note(format!("And {more} more"), cx)))
                .when(refused > 0, |own| {
                    own.child(
                        Button::new("refused")
                            .xsmall()
                            .label(format!("Show {refused} refused again"))
                            .on_click(cx.listener(|own, _, _, cx| {
                                own.refused.clear();
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    fn body(&self, place: &Place) -> String {
        let bodies = self.answer.as_ref().map(|own| &own.bodies);
        bodies.and_then(|own| own.get(place.body)).map_or_default(|own| own.name.clone())
    }

    /// The frame of a place, in words.
    fn frame_text(spot: &Spot, cx: &Context<Self>) -> impl IntoElement + use<> {
        let radius = spot.radius.map(|own| format!("Radius {} mm", number(own * 1e3)));
        v_flex()
            .children(radius.map(|own| Self::note(own, cx)))
            .child(Self::note(format!("At {}", millimetres(spot.position)), cx))
            .child(Self::note(format!("x along {}", direction(spot.axes[0])), cx))
            .child(Self::note(format!("z along {}", direction(spot.axes[2])), cx))
    }

    /// The place that somebody has chosen, with its frame.
    fn chosen(&self, cx: &mut Context<Self>) -> AnyElement {
        let all = v_flex().gap_2().child(Self::head("Frame at a place"));
        let Some(place) = &self.place else {
            let text = "Click a face, an edge or a hole of the other part.";
            let first = self.first.as_ref().map(|own| self.first_text(own, cx));
            return all.child(Self::note(text, cx)).children(first).into_any_element();
        };
        let kinds = place.spots.iter().enumerate().map(|(number, own)| {
            Button::new(("spot", number))
                .xsmall()
                .label(title(&own.feature))
                .selected(number == place.spot)
                .on_click(cx.listener(move |own, _, _, cx| {
                    if let Some(place) = &mut own.place {
                        place.spot = number;
                    }
                    cx.notify();
                }))
        });
        let kinds: Vec<_> = kinds.collect();
        let is_text = self.naming.is_some();
        all.child(format!("On {}", self.body(place)))
            .child(h_flex().gap_1().flex_wrap().children(kinds))
            .children(place.spot().map(|own| Self::frame_text(own, cx)))
            .when(is_text && self.first.is_none(), |own| {
                own.child(
                    Button::new("first")
                        .small()
                        .label("Join it with another place")
                        .tooltip("Then click a place on another part")
                        .on_click(cx.listener(|own, _, _, cx| {
                            own.first = own.place.take();
                            cx.notify();
                        })),
                )
            })
            .children(self.first.as_ref().map(|own| self.first_text(own, cx)))
            .when(is_text && self.first.is_some(), |own| own.child(self.joining(cx)))
            .into_any_element()
    }

    /// The first side of a joint.
    fn first_text(&self, first: &Place, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let feature = first.spot().map_or("place", |own| title(&own.feature)).to_lowercase();
        h_flex()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .child(format!("To be joined with the {feature} of {}", self.body(first))),
            )
            .child(Button::new("no-first").xsmall().label("Forget it").on_click(cx.listener(
                |own, _, _, cx| {
                    own.first = None;
                    cx.notify();
                },
            )))
    }

    /// The kind of a joint between two places, and the button for it.
    fn joining(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let kinds = KINDS.iter().enumerate().map(|(number, own)| {
            Button::new(("own-kind", number))
                .xsmall()
                .label(*own)
                .selected(number == self.kind)
                .on_click(cx.listener(move |own, _, _, cx| {
                    own.kind = number;
                    cx.notify();
                }))
        });
        let kinds: Vec<_> = kinds.collect();
        v_flex().gap_2().child(h_flex().gap_1().flex_wrap().children(kinds)).child(
            Button::new("join")
                .small()
                .primary()
                .label("Join both places")
                .disabled(self.doing.is_some())
                .on_click(cx.listener(|own, _, _, cx| own.join(cx))),
        )
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (line, danger) = (theme.border, theme.danger);
        let mut all = v_flex().w_full().p_3().pr(px(20.0)).gap_2().text_sm().child(self.top(cx));
        if let Some(why) = &self.trouble {
            all = all.child(div().text_color(danger).child(why.clone()));
        }
        if let Some(answer) = self.answer.clone() {
            let parts = &answer.parts;
            let rows: Vec<_> =
                parts.iter().take(MOST).map(|own| self.part(own, cx).into_any_element()).collect();
            let more = parts.len().saturating_sub(MOST);
            let notes = self.notes.iter().take(10).map(|own| Self::note(own.clone(), cx));
            let notes: Vec<_> = notes.collect();
            all = all
                .children(self.changes(cx))
                .children(self.acts(cx))
                .child(self.matter_fields(cx))
                .child(Self::head("Parts"))
                .children(rows)
                .when(more > 0, |own| own.child(Self::note(format!("And {more} more"), cx)))
                .children(notes)
                .children(self.proposals(cx));
        } else if self.trouble.is_none() {
            let text = "Reading the file. A large one can take a minute.";
            all = all.child(Self::note(text, cx));
        }
        // What belongs to a click stays in sight, however long the list is.
        let chosen = (self.place.is_some() || self.first.is_some()).then(|| {
            div().flex_none().p_3().border_t_1().border_color(line).child(self.chosen(cx))
        });
        let list = div().size_full().overflow_y_scrollbar().child(all);
        v_flex()
            .w(SIDE)
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(line)
            .text_sm()
            .child(div().flex_1().min_h_0().w_full().child(list))
            .children(chosen)
    }
}

impl Render for PartsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.stage.ground = ground(cx);
        let stage = if self.scene.is_some() {
            motion::element(self, cx).into_any_element()
        } else {
            div().flex_1().into_any_element()
        };
        // Triangles alone have no faces that a text can name.
        let hint = (self.scene.is_some() && is_step(&self.path)).then(|| {
            let text = "Click a face, an edge or a hole to see the frame that it gives. Drag to turn, \
                        with Shift to move, and scroll to zoom.";
            div().flex_none().px_3().py_1().child(Self::note(text, cx))
        });
        h_flex()
            .size_full()
            .items_start()
            .bg(cx.theme().background)
            .child(v_flex().h_full().flex_1().min_w_0().child(stage).children(hint))
            .child(self.list(cx))
    }
}
