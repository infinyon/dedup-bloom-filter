# Fluvio Deduplication SmartModule

The <code>dedup-filter</code> is a smartmodule that filters out
 duplicate record keys in a specified window.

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
    count: 5 # remember at least 5 last records
    age: 5s # remember records for at least 5 seconds
  filter:
    transform:
      uses: infinyon-labs/dedup-filter@0.0.1  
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
