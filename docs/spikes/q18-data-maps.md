# Spike Q18 — um mapa de issues com o formato de hoje

Corrido em 2026-12-17 sobre o `main` em `4c48622` (0.1.12). Reproduzível com
[`tools/spike-data-maps`](../../tools/spike-data-maps/README.md).

## Conclusão

**O formato de hoje já desenha um mapa de issues exportadas para um ficheiro do repo, e é por isso mesmo que não
serve: confirma tudo, incluindo o que é falso.**

- **Passa.** Um mapa de 6 issues (6 caixas sem `symbol`, 10 setas `then`), em que cada caixa e cada seta cita uma
  linha do export, dá 16 de 16 `confirmed` com proof `text`. Passa com o export em JSON indentado, em JSONL e em JSON
  numa só linha.
- **Confirma mentiras.** Com as mesmas citações, o checker confirmou uma seta com o sentido trocado (o ficheiro diz
  que a 105 bloqueia a 106, a seta diz o contrário), uma dependência inventada (106 bloqueia 102, citando a linha
  `"id": "NON-106"`) e uma issue que não existe (`NON-999`, citando uma linha `"status": "todo"`). O viewer mostrou
  as três com `✓` e, por cima do mapa, "✓ Every part is in the code". Proof `text` prova que a linha existe, não que
  a linha diz o que a caixa ou a seta afirmam.
- **Os ficheiros ignorados são lidos pelo checker.** O scanner e a procura das lacunas não leem ficheiros ignorados,
  mas uma citação é lida diretamente do disco: um export numa pasta do `.gitignore` e outro em `.nonio/data/` foram
  ambos confirmados. Só os secretos, os binários e os ficheiros acima de 2 MB falham.
- **Uma seta `calls` a partir de uma issue passa como `text`.** Sem `symbol` nas pontas, a seta cai para as
  citações, como a documentação diz. Num mapa de código isso é raro; num mapa de dados é a regra.

## Pergunta

Antes de desenhar um formato para dados fornecidos pelo agente: um mapa de issues já passa hoje, se o export estiver
num ficheiro do repo? O que mostra o viewer, e o que parte?

## Método

Um repo git de teste com um ficheiro de código (`src/roots.ts`) e o mesmo export de 6 issues em vários sítios e
formas. O mapa é escrito por `gen.py`; `check_map.rs` chama o `parse_map` e o `check_map` do servidor (o mesmo
caminho de um mapa entregue pelo agente) e, com `SERVE=1`, guarda o mapa e serve-o no viewer real, sem modelo.

## Resultados

| Caso | Resultado |
|---|---|
| `tracker/issues.json`, JSON indentado | 16/16 `confirmed`, `text` |
| `tracker/issues.jsonl`, uma issue por linha | 16/16 `confirmed`, `text` |
| `tracker/issues.min.json`, tudo numa linha (919 bytes) | 16/16 `confirmed`, `text`: todas as citações são a linha 1 |
| `exports/issues.json`, pasta no `.gitignore` | 16/16 `confirmed`, `text` |
| `.nonio/data/issues.json` | 16/16 `confirmed`, `text` |
| `tracker/issues.big.json`, 2,5 MB | 0/16: `file is too large to check` em todas |
| Seta com o sentido trocado, citando a linha certa | `confirmed`, `text` |
| Dependência inventada, citando a linha do id | `confirmed`, `text` |
| Issue inexistente, citando uma linha qualquer do ficheiro | `confirmed`, `text` |
| Caixa de código (`symbol`) no mesmo mapa | `confirmed`, `fact` |
| Seta `then` issue → função, citando o export | `confirmed`, `text` |
| Seta `calls` issue → função, citando o export | `confirmed`, `text` (cai para as citações) |

No viewer (mapa com as três mentiras):

- Desenha: áreas por estado, caixas, setas com etiqueta. Cada caixa mostra `✓ issues.json:<linha>`.
- A linha de estado diz "✓ Every part is in the code", o que é falso para um mapa de issues.
- Um título com `<img src=x onerror=alert(1)>` é desenhado como texto: nenhum elemento `img` criado, nenhum diálogo.
- Os nomes são cortados a cerca de 30 caracteres na caixa (`NON-103 Checker reads se...`).
- Os tipos de caixa são os do código: o épico só pôde ser `entry` e aparece como "Where it starts".

Tamanho, com exports sintéticos em JSONL (cada issue bloqueia duas outras):

| Issues | Setas | Mapa | `parse_map` + check | Primeiras caixas no viewer | Legível |
|---|---|---|---|---|---|
| 40 | 77 | 19 KB | 0,06 s | 1,0 s | sim |
| 150 | 297 | 73 KB | 0,09 s | 1,1 s | não: as setas tapam tudo |
| 400 | 797 | 199 KB | 0,14 s | 1,7 s | não |

O `parse_map` não recusou nenhum: hoje não tem limite ao número de caixas nem de setas (os limites de 12 e de 40
caixas são regras do prompt), nem ao tamanho de `explain`.

## O que não foi medido

- Nenhum modelo escreveu estes mapas: foram gerados por script. Não se sabe o que um agente faz com o pedido de hoje
  (que fala de código) perante dados de um tracker.
- Nenhum tracker real: o export é inventado, com os campos `blocks`, `parent` e `relates_to`.
- O explainer sobre um mapa destes.

## O que isto implica

O caminho "o export vive no repo e tudo o cita" não precisa de código novo, mas dá ao mapa um `confirmed` que não
foi ganho. A proposta que sai daqui (dados fornecidos com um estado próprio, nunca `confirmed`) está em
`avaliacoes/mapas-de-dados.md` no conhecimento do projeto, à espera de decisão.
