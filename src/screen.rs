//! Keeps track of whether a display answers, and sets it up again if needed.

pub trait Driver {
    /// Whether the display acknowledges a command.
    fn answers(&mut self) -> bool;
    fn init(&mut self);
}

pub struct Screen<D> {
    driver: D,
    ready: bool,
}

impl<D: Driver> Screen<D> {
    pub fn new(driver: D) -> Self {
        let mut screen = Self {
            driver,
            ready: false,
        };
        screen.set_up();
        screen
    }

    /// The driver, if the display answered the last time it was set up.
    pub fn ready(&mut self) -> Option<&mut D> {
        self.ready.then_some(&mut self.driver)
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    fn set_up(&mut self) {
        // Ask first: with a blocked bus, every command of the setup would take 10 ms.
        self.ready = self.driver.answers() && {
            self.driver.init();
            self.driver.answers()
        };
    }

    /// Set the display up after an error, or if it didn't answer before.
    /// Returns whether it has to be drawn again.
    pub fn repair(&mut self, error: bool) -> bool {
        if self.ready && !error {
            return false;
        }
        self.set_up();
        self.ready
    }
}
