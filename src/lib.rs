#![deny(missing_docs)]

//! # Fluvio Deduplication Smartmodule
//!
//! Implements a configurable filter smartmodule to use for deduplication

mod config;
mod filter;

pub use config::FilterConfig;
pub use filter::Filter;

#[cfg(feature = "smartmodule")]
mod smartmodule {
    use std::{
        num::{NonZeroI64, NonZeroUsize},
        ops::DerefMut,
        sync::Mutex,
    };

    use fluvio_smartmodule::{
        dataplane::smartmodule::SmartModuleExtraParams, eyre, smartmodule, Error, Record, Result,
    };
    use once_cell::sync::OnceCell;

    use super::{Filter, FilterConfig};

    static FILTER: OnceCell<Mutex<Filter>> = OnceCell::new();

    #[smartmodule(filter)]
    fn filter(record: &Record) -> Result<bool> {
        let mut filter = get_filter()?;

        Ok(filter.insert_record(record))
    }

    #[smartmodule(look_back)]
    fn look_back(record: &Record) -> Result<()> {
        let mut filter = get_filter()?;

        filter.insert_record(record);

        Ok(())
    }

    #[smartmodule(init)]
    fn init(params: SmartModuleExtraParams) -> Result<()> {
        let num_records = params
            .get("count")
            .ok_or_else(|| eyre!("param 'count' is required but not found"))?;
        let num_records = num_records
            .parse()
            .map_err(|e| eyre!("failed to parse 'count': {}", e))?;
        let num_records =
            NonZeroUsize::new(num_records).ok_or_else(|| eyre!("'count' can't be zero"))?;

        let age = params
            .get("age")
            .map(|age| {
                let age: i64 = age
                    .parse()
                    .map_err(|e| eyre!("failed to parse 'age': {}", e))?;
                let age = NonZeroI64::new(age).ok_or_else(|| eyre!("'age' can't be zero"))?;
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

    fn get_filter() -> Result<impl DerefMut<Target = Filter>> {
        FILTER
            .get()
            .ok_or_else(|| eyre!("uninitialized filter"))?
            .lock()
            .map_err(|e| eyre!("lock poisioned {e}"))
    }
}
