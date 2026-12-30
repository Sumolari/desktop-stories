use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use da_engine::GameState;
use da_formats::GameData;
use da_player::{Intent, Player};

enum Question {
    Decide(Box<GameState>),
    /// The player forgets all that it tried.
    Forget,
}

/// What the player decided.
pub struct Answer {
    pub intent: Intent,
    pub trace: Vec<String>,
}

/// A player that thinks on its own thread: a hard zone can take seconds, and the picture
/// must go on.
pub struct Mind {
    questions: Sender<Question>,
    answers: Receiver<Answer>,
    thinks: bool,
}

impl Mind {
    pub fn new(game: GameData) -> Self {
        let (questions, asked) = channel();
        let (answer, answers) = channel();
        thread::spawn(move || {
            let mut player = Player::new();
            for question in asked {
                match question {
                    Question::Decide(state) => {
                        let intent = player.decide(&game, &state);
                        let trace = player.take_trace();
                        if answer.send(Answer { intent, trace }).is_err() {
                            return;
                        }
                    }
                    Question::Forget => player = Player::new(),
                }
            }
        });
        Self {
            questions,
            answers,
            thinks: false,
        }
    }

    pub const fn thinks(&self) -> bool {
        self.thinks
    }

    /// Asks for the next intent in `state`. The player gets one state at a time.
    pub fn ask(&mut self, state: &GameState) {
        let question = Question::Decide(Box::new(state.clone()));
        self.thinks = self.questions.send(question).is_ok();
    }

    pub fn forget(&self) {
        self.questions.send(Question::Forget).ok();
    }

    /// The answer, when it is there. `Err` when the player crashed.
    pub fn answer(&mut self) -> Result<Option<Answer>, ()> {
        match self.answers.try_recv() {
            Ok(answer) => {
                self.thinks = false;
                Ok(Some(answer))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(()),
        }
    }

    /// As [`Self::answer`], but waits for the player.
    pub fn wait(&mut self) -> Result<Option<Answer>, ()> {
        self.thinks = false;
        self.answers.recv().map(Some).map_err(|_| ())
    }
}
