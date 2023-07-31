# Fluvio Deduplication SmartModule

The `dedup-filter` is a smartmodule to serve deterministic deduplication use cases.

It will filter duplicate records in a given window.

## Usage
Guide on how to use this smartmodule.

### Using on topic
Example topic configuration:

```yaml
# topic.yaml
version: 0.1.0
meta:
  name: topic-with-dedup
deduplication:
  bounds:
    count: 5 # only last 5 records go to the window
  filter:
    transform:
      uses: infinyon-labs/dedup-filter@0.0.1
      with:
        count: 5
```

Create a topic with this config:
```bash
fluvio topic create -c topic.yaml
```

### Using on connector
Configuration is similar to using it on `topic`. But it is under `topic/deduplication` field.

```yaml
# connector-config.yaml
meta:
  version: 0.2.3
  name: cat-facts
  type: http-source
  topic: 
    meta:
      name: cat-facts
    deduplication:
      bounds: ...
      filter: ...
http:
  endpoint: "https://catfact.ninja/fact"
  interval: 10s  
```

## Parameters

- `count`: This is the minimum number of records the filter will remember. It doesn't guarantee to remember records that came `count` records before now.
- `num_frames`: Number of internal frames the filter will use. It can be changed to tune memory/execution_time tradeoff. More info can be found in [the docs](https://github.com/infinyon/dedup-filter/blob/b022ce44a7116d97c3e7898573c17317b30689a5/src/config.rs#L16C34-L16C34).

