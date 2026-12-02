//! Preferencias persistidas como TOML en el directorio de configuración XDG.

use serde::{Deserialize, Serialize};
use std::{
    error::Error,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
};

pub const DEFAULT_COLOR: &str = "#F4D478";
pub const STUDY_MAX: u32 = 180;
pub const BREAK_MAX: u32 = 60;
pub const MIN_OPACITY: f64 = 0.30;
pub const MAX_OPACITY: f64 = 0.95;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub color: String,
    pub study_minutes: u32,
    pub break_minutes: u32,
    pub opacity: f64,
    pub auto_start: bool,
    pub sound: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            color: DEFAULT_COLOR.into(),
            study_minutes: 25,
            break_minutes: 5,
            opacity: 0.72,
            auto_start: false,
            sound: false,
        }
    }
}

impl Config {
    fn path() -> io::Result<PathBuf> {
        dirs::config_dir()
            .map(|base| base.join("minimal-pomodoro/config.toml"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Directorio XDG no disponible"))
    }

    /// Recupera valores utilizables incluso si el TOML se editó a mano.
    pub fn load() -> Self {
        let result = Self::path().and_then(fs::read_to_string);
        match result {
            Ok(raw) => match toml::from_str::<Self>(&raw) {
                Ok(mut config) => {
                    if !valid_color(&config.color) {
                        config.color = DEFAULT_COLOR.into();
                    }
                    config.study_minutes = config.study_minutes.clamp(1, STUDY_MAX);
                    config.break_minutes = config.break_minutes.clamp(1, BREAK_MAX);
                    config.opacity = if config.opacity.is_finite() {
                        config.opacity.clamp(MIN_OPACITY, MAX_OPACITY)
                    } else {
                        Self::default().opacity
                    };
                    config
                }
                Err(error) => {
                    eprintln!("No se pudo interpretar la configuración: {error}");
                    Self::default()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let config = Self::default();
                config.persist();
                config
            }
            Err(error) => {
                eprintln!("No se pudo leer la configuración: {error}");
                Self::default()
            }
        }
    }

    pub fn persist(&self) {
        if let Err(error) = self.save() {
            eprintln!("No se pudo guardar la configuración: {error}");
        }
    }

    /// Reemplaza el TOML solo cuando el archivo temporal se escribió completo.
    fn save(&self) -> Result<(), Box<dyn Error>> {
        let data = toml::to_string_pretty(self)?;
        let path = Self::path()?;
        fs::create_dir_all(path.parent().expect("ruta de configuración con directorio"))?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        let result = file.write_all(data.as_bytes()).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&temporary, &path));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result?;
        Ok(())
    }
}

fn valid_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
