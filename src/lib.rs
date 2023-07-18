#![deny(missing_docs)]

//! # Fluvio Deduplication Smartmodule
//!
//! Implements a configurable filter smartmodule to use for deduplication

use std::{
    num::{NonZeroU32, NonZeroUsize},
    sync::Mutex,
};

use fluvio_smartmodule::{
    dataplane::smartmodule::SmartModuleExtraParams, eyre, smartmodule, Error, Record, Result,
};
use once_cell::sync::OnceCell;

mod config;
mod filter;

pub use config::FilterConfig;
pub use filter::Filter;

static FILTER: OnceCell<Mutex<Filter>> = OnceCell::new();

#[smartmodule(filter)]
fn filter(record: &Record) -> Result<bool> {
    // Try to get the key of the record.
    // If there is no key, we assume the record is unique.
    let key = if let Some(key) = &record.key {
        key
    } else {
        return Ok(true);
    };

    let mut filter = FILTER
        .get()
        .ok_or_else(|| eyre!("uninitialized filter"))?
        .lock()
        .map_err(|e| eyre!("lock poisioned {e}"))?;

    let timestamp = get_absolute_timestamp_of_record(record);

    Ok(filter.insert(key.as_ref(), timestamp))
}

#[smartmodule(look_back)]
fn look_back(record: &Record) -> Result<()> {
    let mut filter = FILTER
        .get()
        .ok_or_else(|| eyre!("uninitialized filter"))?
        .lock()
        .map_err(|e| eyre!("lock poisioned {e}"))?;

    // simply insert the record into the filter
    if let Some(key) = &record.key {
        let timestamp = get_absolute_timestamp_of_record(record);
        filter.insert(key.as_ref(), timestamp);
    }

    Ok(())
}

#[smartmodule(init)]
fn init(params: SmartModuleExtraParams) -> Result<()> {
    let num_records = params
        .get("num_records")
        .ok_or_else(|| eyre!("param 'num_records' is required but not found"))?;
    let num_records = num_records
        .parse()
        .map_err(|e| eyre!("failed to parse 'num_records': {}", e))?;
    let num_records =
        NonZeroUsize::new(num_records).ok_or_else(|| eyre!("'num_records' can't be zero"))?;

    let age = params
        .get("age")
        .map(|age| {
            let age: u32 = age
                .parse()
                .map_err(|e| eyre!("failed to parse 'age': {}", e))?;
            let age = NonZeroU32::new(age).ok_or_else(|| eyre!("'age' can't be zero"))?;
            Ok::<_, Error>(age)
        })
        .transpose()?;

    let num_frames = params
        .get("num_frames")
        .ok_or_else(|| eyre!("param 'num_frames' is required but not found"))?;
    let num_frames = num_frames
        .parse()
        .map_err(|e| eyre!("failed to parse 'num_frames': {}", e))?;
    let num_frames =
        NonZeroUsize::new(num_frames).ok_or_else(|| eyre!("'num_frames' can't be zero"))?;

    let filter_config = FilterConfig {
        num_records,
        age,
        num_frames,
    };

    let filter = Filter::new(filter_config);

    FILTER
        .set(filter.into())
        .map_err(|_| eyre!("unable to set filter"))?;

    Ok(())
}

/// Get the absolute timestamp of a record.
///
/// This isn't implemented properly due to current limitations.
///
/// TODO: fix this when the real absolute timestamp is available.
fn get_absolute_timestamp_of_record(record: &Record) -> i64 {
    record.get_header().get_offset_delta()
}
