# Spike Q18: mapas de dados fornecidos

Ficheiros do spike descrito em [`docs/spikes/q18-data-maps.md`](../../docs/spikes/q18-data-maps.md).

- `issues.json`: o export de exemplo (6 issues de um épico, com `blocks`, `parent` e `relates_to`).
- `gen.py <repo> <ficheiro do export> <mapa de saída> [lies|mixed]`: escreve um mapa que cita o export. `lies`
  junta uma seta invertida, uma dependência inventada e uma issue que não existe; `mixed` junta uma caixa de código e
  setas entre uma issue e essa caixa.
- `check_map.rs`: corre `parse_map` e `check_map` sobre um repo qualquer e imprime o relatório. Para o correr, copiar
  para `crates/nonio-server/examples/` (não fica lá porque não é um exemplo do produto):

```sh
cp tools/spike-data-maps/check_map.rs crates/nonio-server/examples/zz_data.rs
REPO=/tmp/dm/repo MAP=/tmp/dm/lies.map.json cargo run -p nonio-server --example zz_data
REPO=… MAP=… SERVE=1 PORT=4555 cargo run -p nonio-server --example zz_data   # e abre o link impresso
```
