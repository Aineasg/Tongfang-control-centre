//! Modes, fans and battery protection: thin wrappers over `ec-hal`.
//!
//! Separate from `AppState` because an EC change must not overlap another: the
//! GUI runs this on its own thread, and being one thread keeps the calls in order.

use ec_hal::{
    AcpiMailbox, Command, CustomSettings, EcError, FactoryTables, ModeState, Paths,
    factory_tables, mode_state, run,
};

use crate::custom_store::{self, CustomSlots};
use gpu_hal::lact::ClockOffsets;

pub struct EcDesk {
    mailbox: AcpiMailbox,
    /// An error here only disables EC changes; the rest of the app works.
    paths: Result<Paths, EcError>,
}

impl EcDesk {
    pub fn new() -> Self {
        Self { mailbox: AcpiMailbox, paths: Paths::standard() }
    }

    fn paths(&self) -> Result<Paths, EcError> {
        match &self.paths {
            Ok(paths) => Ok(paths.clone()),
            Err(error) => Err(EcError::Refused(error.to_string())),
        }
    }

    /// Write one command. A custom setup that was written is also saved.
    pub fn run_ec(
        &mut self,
        command: &Command,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<(), EcError> {
        let paths = self.paths()?;
        run(&mut self.mailbox, command, &paths, progress)?;
        if let Command::Custom(settings) = command {
            custom_store::save(settings)
                .map_err(|error| EcError::Refused(format!("applied, but not saved: {error}")))?;
        }
        Ok(())
    }

    pub fn mode_state(&mut self) -> Result<ModeState, EcError> {
        let paths = self.paths()?;
        mode_state(&mut self.mailbox, &paths)
    }

    /// Asks the EC the first time, then reads the saved copy.
    pub fn factory_tables(&mut self) -> Result<FactoryTables, EcError> {
        let paths = self.paths()?;
        factory_tables(&mut self.mailbox, &paths)
    }

    /// Your last saved custom setup, or the vendor's default.
    pub fn custom_settings(&mut self) -> Result<CustomSettings, EcError> {
        let tables = self.factory_tables()?;
        Ok(custom_store::load(&tables))
    }

    /// The saved factory tables only; never talks to the EC.
    pub fn saved_factory_tables(&self) -> Option<FactoryTables> {
        let paths = self.paths().ok()?;
        ec_hal::factory::load(&paths.database).ok().flatten()
    }

    /// The saved profiles; never talks to the EC.
    pub fn custom_slots(&self) -> CustomSlots {
        custom_store::slots(self.saved_factory_tables().as_ref())
    }

    pub fn rename_custom_slot(&mut self, slot: usize, name: &str) -> Result<(), EcError> {
        custom_store::rename(slot, name).map_err(|error| EcError::Refused(error.to_string()))
    }

    /// Write a profile and, only if that worked, save it as the one in use.
    pub fn apply_custom(
        &mut self,
        slot: usize,
        settings: &CustomSettings,
        gpu: Option<ClockOffsets>,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<(), EcError> {
        let paths = self.paths()?;
        let command = Command::Custom(Box::new(settings.clone()));
        run(&mut self.mailbox, &command, &paths, progress)?;
        custom_store::save_in(slot, settings, gpu)
            .map_err(|error| EcError::Refused(format!("applied, but not saved: {error}")))
    }

    /// Apply a saved profile as it is, the way the window's Apply does.
    pub fn apply_saved_slot(&mut self, slot: usize) -> Result<Command, EcError> {
        let tables = self.factory_tables()?;
        let slots = custom_store::slots(Some(&tables));
        if slots.saved.get(slot) != Some(&true) {
            return Err(EcError::Refused("nothing is saved in that profile".to_string()));
        }
        let settings = &slots.setups[slot];
        self.apply_custom(slot, settings, slots.gpu[slot], &mut |_, _| {})?;
        Ok(Command::Custom(Box::new(settings.clone())))
    }

    pub fn saved_custom_settings(&self) -> Option<CustomSettings> {
        self.saved_factory_tables().map(|tables| custom_store::load(&tables))
    }
}

impl Default for EcDesk {
    fn default() -> Self {
        Self::new()
    }
}
