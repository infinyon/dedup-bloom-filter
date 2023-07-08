use std::sync::Mutex;

use fluvio_smartmodule::{
    dataplane::smartmodule::SmartModuleExtraParams, eyre, smartmodule, Record, Result,
};
use once_cell::sync::OnceCell;

mod filter;

use filter::{Filter, FilterConfig};

static FILTER: OnceCell<Mutex<Filter>> = OnceCell::new();

#[smartmodule(filter)]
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

    Ok(filter.insert(key.as_ref().to_vec()))
}

#[smartmodule(look_back)]
pub fn look_back(record: &Record) -> Result<()> {
    let mut filter = FILTER
        .get()
        .ok_or_else(|| eyre!("uninitialized filter"))?
        .lock()
        .map_err(|e| eyre!("lock poisioned {e}"))?;
    if let Some(key) = &record.key {
        filter.insert(key.as_ref().to_vec());
    }
    Ok(())
}

#[smartmodule(init)]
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
