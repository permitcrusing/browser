/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#![deny(unsafe_code)]

//! A crate to hold very common types in Servo.
//!
//! You should almost never need to add a data type to this crate. Instead look for
//! a more shared crate that has fewer dependents.

pub mod cross_process_instant;
pub mod generic_channel;
#[macro_use]
pub mod id;
pub mod print_tree;
mod rope;
pub mod text;
pub mod threadboost;
pub mod threadpool;
mod unicode_block;

use std::fs::File;
use std::io::{self, BufReader, BufWriter};
use std::path::Path;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use log::{trace, warn};
use malloc_size_of_derive::MallocSizeOf;
pub use rope::{Rope, RopeChars, RopeIndex, RopeMovement, RopeSlice};
use serde::{Deserialize, Serialize};
use webrender_api::Epoch as WebRenderEpoch;

type ReadCookieJar = fn(&Path) -> io::Result<Option<Vec<u8>>>;
type WriteCookieJar = fn(&Path, &[u8]) -> io::Result<()>;
static COOKIE_STORAGE: OnceLock<(ReadCookieJar, WriteCookieJar)> = OnceLock::new();
static COOKIE_LOAD_FAILED: AtomicBool = AtomicBool::new(false);

/// Install the embedding application's cookie persistence before starting Servo.
pub fn install_cookie_storage(read: ReadCookieJar, write: WriteCookieJar) -> io::Result<()> {
    COOKIE_STORAGE
        .set((read, write))
        .map_err(|_| io::Error::other("Cookie storage has already been installed"))
}

pub fn read_json_from_file<T>(data: &mut T, config_dir: &Path, filename: &str)
where
    T: for<'de> Deserialize<'de>,
{
    if filename == "cookie_jar.json" {
        if let Some((read, _)) = COOKIE_STORAGE.get() {
            match read(config_dir) {
                Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                    Ok(value) => *data = value,
                    Err(error) => {
                        COOKIE_LOAD_FAILED.store(true, Ordering::Release);
                        warn!("Could not deserialize protected cookies: {error}");
                    }
                },
                Ok(None) => {}
                Err(error) => {
                    COOKIE_LOAD_FAILED.store(true, Ordering::Release);
                    warn!("Could not read protected cookies: {error}");
                }
            }
            return;
        }
    }

    let path = config_dir.join(filename);
    let display = path.display();

    let file = match File::open(&path) {
        Err(why) => {
            warn!("couldn't open {}: {}", display, why);
            return;
        }
        Ok(file) => file,
    };
    let buf_reader = BufReader::new(file);

    match serde_json::from_reader(buf_reader) {
        Ok(decoded_buffer) => *data = decoded_buffer,
        Err(why) => warn!("Could not deserialize file {}", why),
    }
}

pub fn write_json_to_file<T>(data: &T, config_dir: &Path, filename: &str)
where
    T: Serialize,
{
    if filename == "cookie_jar.json" {
        if let Some((_, write)) = COOKIE_STORAGE.get() {
            if COOKIE_LOAD_FAILED.load(Ordering::Acquire) {
                warn!("Preserving protected cookies after a previous read failure");
                return;
            }
            let result = serde_json::to_vec(data)
                .map_err(io::Error::other)
                .and_then(|bytes| write(config_dir, &bytes));
            if let Err(error) = result {
                warn!("Could not save protected cookies: {error}");
            }
            return;
        }
    }

    let path = config_dir.join(filename);
    let display = path.display();

    let mut file = match File::create(&path) {
        Err(why) => panic!("couldn't create {}: {}", display, why),
        Ok(file) => file,
    };
    let mut writer = BufWriter::new(&mut file);
    serde_json::to_writer_pretty(&mut writer, data).expect("Could not serialize to file");
    trace!("successfully wrote to {display}");
}

/// A struct for denoting the age of messages; prevents race conditions.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Deserialize,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
    MallocSizeOf,
)]
pub struct Epoch(pub u32);

impl Epoch {
    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

impl From<Epoch> for WebRenderEpoch {
    fn from(val: Epoch) -> Self {
        WebRenderEpoch(val.0)
    }
}

pub trait WebRenderEpochToU16 {
    fn as_u16(&self) -> u16;
}

impl WebRenderEpochToU16 for WebRenderEpoch {
    /// The value of this [`Epoch`] as a u16 value. Note that if this Epoch's
    /// value is more than u16::MAX, then the return value will be modulo
    /// u16::MAX.
    fn as_u16(&self) -> u16 {
        (self.0 % u16::MAX as u32) as u16
    }
}
