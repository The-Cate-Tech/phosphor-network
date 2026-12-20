# Phosphor and local models (planned for 0.2)

Not built in 0.1.0. This page fixes the rules before any code exists.

## The bus

JSON lines over `$XDG_RUNTIME_DIR/phosphor-network.sock`, mode 0600, **off by
default** (a switch in Preferences). Never on the network.
`phosphor-network --tool-schema` will print OpenAI-style function
definitions.

## Tools

| Tool | Does |
|---|---|
| `adapters` | What each radio can do (same data as the Adapters page). |
| `hotspot_status` | The status light and the loaded plan. |
| `devices` | Connected devices, data used. |
| `connections` | (with the 0.2 timeline) which addresses a device contacted. |
| `propose_block` | Propose blocking a device. You approve in a preview. |
| `panic` | Propose the panic switch. You approve. |

## The fence

- Phosphor may **read** everything above.
- Phosphor may **propose** a block or a panic. Nothing happens until you
  press Apply in the preview. There is no auto-apply.
- Phosphor may **never** turn off VPN required, switch to Direct mode,
  remove the kill switch, unblock a device, or change isolation. Those are
  human-only buttons with warnings.
- Facts come from code; words come from the model. The engine reports data
  used and addresses; the model explains ("this TV keeps contacting an ad
  server"). AI output is labelled as AI output.
- The app works fully without a model.
