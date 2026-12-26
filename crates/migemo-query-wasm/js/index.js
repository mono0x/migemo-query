// 128ビットSIMDの命令だけを含む最小のモジュールを読み込めるかで、対応しているかを調べる
const supportsSimd = WebAssembly.validate(
  new Uint8Array([
    0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0, 65, 0, 253, 15, 253, 98, 11,
  ]),
);

const bindings = await (supportsSimd
  ? import("./simd/migemo_query_wasm.js")
  : import("./scalar/migemo_query_wasm.js"));
await bindings.default();

export const { Dictionary, Query, RegexSyntax } = bindings;
