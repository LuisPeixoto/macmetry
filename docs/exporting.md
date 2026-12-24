# Exporting to monitoring

In **My Macs > Export for monitoring**. Each is off until you turn it on. Only the numbers in
[Metrics](metrics.md) are exported, and a reading your Mac does not have is left out, not sent as zero.

## Prometheus

Serves `http://localhost:9464/metrics`, for this Mac only. **Let other machines read it** opens it on your network and
requires the token shown there:

```yaml
scrape_configs:
  - job_name: macmetry
    static_configs: [{ targets: ["mac.local:9464"] }]
    authorization: { credentials: "the token" }
```

It is plain HTTP, as Prometheus targets are: on a network you do not trust, others can read the numbers and the token.

Without the app, the command line serves the same page:

```bash
macmetry serve
MACMETRY_TOKEN=at-least-16-characters macmetry serve --network
```

## OpenTelemetry

Sends OTLP over HTTP (JSON) once a minute to the address you type, such as `https://collector.example:4318`; the
`/v1/metrics` path is added when the address has none. It must be HTTPS unless the collector is on this Mac. A header the
collector asks for, such as `Authorization: Bearer …`, is kept in `exporters.json`, readable only by you, and is not
shown again. It is sent only to the collector it was saved for: change the address and save it again. Redirects are not followed and no proxy is used.

## CSV and JSON

What each paired Mac last said, from the same card. The readings of this Mac over time are exported from
[History](history.md).
