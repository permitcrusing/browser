use servo::{CompositionEvent, CompositionState, ImeEvent, InputEvent, WebView};
use slint::winit_030::winit::event::Ime;

#[derive(Default)]
pub struct Composition {
    composing: bool,
}

impl Composition {
    pub fn send(&mut self, view: &WebView, event: &Ime) {
        let emit = |state, data: String| {
            view.notify_input_event(InputEvent::Ime(ImeEvent::Composition(CompositionEvent {
                state,
                data,
            })));
        };
        match event {
            Ime::Enabled => {}
            Ime::Preedit(text, _) => {
                if !self.composing && !text.is_empty() {
                    emit(CompositionState::Start, String::new());
                    self.composing = true;
                }
                if self.composing {
                    emit(CompositionState::Update, text.clone());
                }
            }
            Ime::Commit(text) => {
                if !self.composing {
                    emit(CompositionState::Start, String::new());
                }
                emit(CompositionState::End, text.clone());
                self.composing = false;
            }
            Ime::Disabled => {
                self.composing = false;
                view.notify_input_event(InputEvent::Ime(ImeEvent::Dismissed));
            }
        }
    }
}
