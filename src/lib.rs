#![deny(missing_docs)]
#![cfg_attr(test, deny(rust_2018_idioms))]

//! # Fluvio Deduplication Smartmodule
//!
//! Implements a configurable deterministic/probabilistic filter smartmodule to use for deduplication

use std::sync::Mutex;

use fluvio_smartmodule::{
    dataplane::smartmodule::SmartModuleExtraParams, eyre, smartmodule, Record, Result,
};
use once_cell::sync::OnceCell;

mod filter;

use filter::Filter;
pub use filter::{FilterConfig, FilterConfigKind};

static FILTER: OnceCell<Mutex<Filter>> = OnceCell::new();

#[smartmodule(filter)]
/// Try to get the uniqueness key of the record.
/// If there is no key, we assume the record is unique.
pub fn filter(record: &Record) -> Result<bool> {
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

    let key = key.as_ref().to_vec();
    let timestamp = get_absolute_timestamp_of_record(record);

    Ok(filter.insert(key, timestamp))
}

/// simply insert each record into the filter
#[smartmodule(look_back)]
pub fn look_back(record: &Record) -> Result<()> {
    let mut filter = FILTER
        .get()
        .ok_or_else(|| eyre!("uninitialized filter"))?
        .lock()
        .map_err(|e| eyre!("lock poisioned {e}"))?;
    if let Some(key) = &record.key {
        let key = key.as_ref().to_vec();
        let timestamp = get_absolute_timestamp_of_record(record);

        filter.insert(key, timestamp);
    }
    Ok(())
}

#[smartmodule(init)]
/// read config and initialize the filter
fn init(params: SmartModuleExtraParams) -> Result<()> {
    let filter_config = params
        .get("filter_config")
        .ok_or_else(|| eyre!("filter_config not found"))?;
    let filter_config: FilterConfig = serde_json::from_str(filter_config)
        .map_err(|e| eyre!("failed to parse filter_config: {e}"))?;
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
