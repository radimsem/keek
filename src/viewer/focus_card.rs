use super::{
    checklist_view::{self, Checklist, ChecklistOpen, ChecklistPanel, Pointer},
    end_card,
    footer_content::FooterContent,
    footer_view::{self, FooterButton, FooterView, Hover, SessionColour},
    paused_card, rail_panels,
    rail_view::HoverSpot,
    ui::{primary_click, surface},
};
use crate::{
    ipc::SessionSnapshot,
    slots::{CardGeometry, Slot},
};
use gtk4::{self as gtk, prelude::*};
use gtk4_layer_shell::{Layer, LayerShell};
use std::cell::RefCell;

pub(super) struct FocusCard {
    pub hover: Hover,
    pub checklist: Checklist,
    monitor: gtk::gdk::Monitor,
    footer_slot: Slot,
    panel: RefCell<Option<OpenPanel>>,
    footer: gtk::Window,
    surface: gtk::Window,
    paused: gtk::Window,
    body: gtk::Overlay,
    content: FooterContent,
    end_card: Option<Box<end_card::EndCard>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardPointer {
    Body(Hover),
    Checked(Pointer),
}

struct OpenPanel {
    spot: HoverSpot,
    view: ChecklistPanel,
    window: gtk::Window,
}

impl FocusCard {
    pub fn new(
        monitor: &gtk::gdk::Monitor,
        geometry: CardGeometry,
        view: &FooterView,
        snapshot: &SessionSnapshot,
        activate: impl Fn(FooterButton) + 'static,
        activate_body: impl Fn() + Clone + 'static,
        pointer: impl Fn(CardPointer) + 'static,
    ) -> Self {
        let footer = surface(monitor, Layer::Top, "keek-footer", geometry.footer);
        let surface = surface(monitor, Layer::Bottom, "keek-footer", geometry.body);
        let paused = paused_card::new(geometry, monitor);
        let body = gtk::Overlay::new();
        let edge = gtk::Box::new(gtk::Orientation::Vertical, 0);
        edge.add_css_class("card-edge");
        edge.set_can_target(false);
        body.add_overlay(&edge);
        surface.set_child(Some(&body));
        let pointer = std::rc::Rc::new(pointer);
        let content = FooterContent::new(view, activate, {
            let pointer = pointer.clone();
            move |over| pointer(CardPointer::Checked(over))
        });
        footer.set_child(Some(&content.row));
        surface.add_controller(primary_click(activate_body.clone()));
        paused.add_controller(primary_click(activate_body));

        let motion = gtk::EventControllerMotion::new();
        let enter = pointer.clone();
        motion.connect_enter(move |_, _, _| enter(CardPointer::Body(Hover::Over)));
        motion.connect_leave(move |_| pointer(CardPointer::Body(Hover::Away)));
        surface.add_controller(motion);

        let mut card = Self {
            hover: Hover::Away,
            checklist: Checklist::default(),
            monitor: monitor.clone(),
            footer_slot: geometry.footer,
            panel: RefCell::new(None),
            footer,
            surface,
            paused,
            body,
            content,
            end_card: None,
        };
        card.update_end(snapshot, geometry);
        card
    }

    pub fn end_note(&self) -> Option<end_card::EndNote> {
        self.end_card.as_ref().and_then(|end| end.note())
    }

    pub fn update_end(&mut self, snapshot: &SessionSnapshot, geometry: CardGeometry) {
        end_card::update_slot(&mut self.end_card, &self.body, snapshot, geometry);
        if self.end_card.is_some() {
            self.footer.set_layer(Layer::Bottom);
        }
    }

    pub fn draw(
        &self,
        view: &FooterView,
        colour: SessionColour,
        toggle: Option<ChecklistOpen>,
        panel: Option<ChecklistPanel>,
    ) {
        let mut classes = vec!["footer", colour.css_class()];
        if let Some(class) = view.label.css_class() {
            classes.push(class);
        }
        self.footer.set_css_classes(&classes);
        classes[0] = "hover-surface";
        self.surface.set_css_classes(&classes);
        self.content.draw(view, toggle);
        self.sync_panel(panel);
    }

    fn sync_panel(&self, view: Option<ChecklistPanel>) {
        let spot = view.as_ref().and_then(|_| {
            let right = self.content.checked_right(&self.footer)?;
            Some(checklist_view::panel_spot(self.footer_slot, right))
        });
        let mut open = self.panel.borrow_mut();
        let (Some(view), Some(spot)) = (view, spot) else {
            close_panel(&mut open);
            return;
        };
        if let Some(panel) = open.as_mut()
            && panel.spot == spot
        {
            if panel.view != view {
                panel
                    .window
                    .set_child(Some(&rail_panels::checklist_widget(&view)));
                panel.view = view;
            }
            return;
        }
        close_panel(&mut open);
        let window = rail_panels::checklist_surface(&self.monitor, spot, &view);
        window.set_visible(true);
        *open = Some(OpenPanel { spot, view, window });
    }

    pub fn is_shown(&self) -> bool {
        self.surface.is_visible()
    }

    pub fn set_visible(&self, shown: bool, snapshot: &SessionSnapshot) {
        let paused = shown && footer_view::is_paused(snapshot);
        if paused && !self.paused.is_visible() {
            self.footer.set_visible(false);
        }
        // Mapping the footer last keeps its overlapping edge above the card surfaces.
        self.surface.set_visible(shown);
        self.paused.set_visible(paused);
        self.footer.set_visible(shown);
    }

    pub fn close(self) {
        close_panel(&mut self.panel.borrow_mut());
        self.footer.close();
        self.surface.close();
        self.paused.close();
    }
}

fn close_panel(panel: &mut Option<OpenPanel>) {
    if let Some(panel) = panel.take() {
        panel.window.close();
    }
}
