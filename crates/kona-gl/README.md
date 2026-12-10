# kona-gl

The InfiniteReality (KONA) pipe as a [`gl-core`](../gl-core) geometry back end (`gl_core::Geometry`). The pipe transforms, lights and rasterises for itself, so this crate only
turns `gl-core`'s object-space vertices and changed state into the token words the pipe's firmware runs. [`kona`](../kona) checks those words (`glwire`) and writes them to the command FIFO
(`glsub`); [`drivers/kona-gl`](../../drivers/kona-gl) is the ICD that sends them.

- `token`: one encoder per sender the kona readings give (begin and end, colour, normal, vertex, matrix mode, load identity and matrix, viewport, scissor, enable and disable, the depth,
  cull, front-face and blend functions, clear and its values, light, material, light model, colour material, flush, finish). An encoder returns `false` and writes nothing where the library's
  sender would send its error token. Doubles go high word first; a matrix is sixteen floats in memory order.
- `geometry`: `TokenGeometry` and its `Handle`. State groups go out when they change, lights under the identity matrix (the positions are already in eye space) with the modelview matrix loaded again
  after, vertices as four-float positions, the colour and normal only when they change. `make_current` replays everything. `can` is false for a state the sender refuses, which `gl-core` answers by drawing the frame on the CPU path.
- `table`: the 199 entry points the kona command map grades established (`ESTABLISHED`) and 19 more whose senders the per-function readings establish (`READ`), each with its token and
  payload words, and `allowed(name)`, which is false for everything else and for the refused forms.

**Refused, not guessed.** Texturing (the frame goes to the CPU path: no texture token's payload is read), a point size other than 1 (the point-size token has a second payload word of unknown
meaning; only points are dropped and counted), blend factors and other values the sender answers with its error token, the packed byte and short forms (the map's count is components, not stored words), the
integer forms of `glTexGen` and `glColorTableParameter` (how the sender converts is unknown), and the buffer configuration (its ten words are not in the pages, so none are sent unless the caller supplies them with `Buffers::Config`).
`glFinish` is sent, but the wait for the pipe's reply word is not: the return page it needs is not built.

**Sources.** kona `software/opengl/libglcore-functions.md`, `libglcore-driver-functions.md` and `gl-command-map.tsv`, `formats/token/command-table.md` sections 2 and 3; token numbers from `kona-defs`.
**Test.** `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p kona-gl`: the back end driven through `gl-core`'s context, the encoders' refusals and the table's agreement with `kona::glwire`.
