import { criarClienteCep } from "../src/index.js";
import { source } from "./ler-cep3.js";
import assert from "node:assert/strict";
import { dirname } from "node:path";
const [path, config] = Bun.argv.slice(2);
const bin = await Bun.file(path).bytes();
const regionais = await Bun.file(config).json();
const files = [bin];
for (let i = 0; i < 10; i++) files.push(await Bun.file(dirname(config) + "/" + i + ".bin").bytes());
const keys = Array.from(source(bin), (r) => String(r[0]).padStart(8, "0"));
for (const mode of ["frio", "repetido", "vizinho", "ausente"]) {
  for (const regional of [false, true]) {
    let bytes = 0,
      calls = 0;
    for (let i = 0; i < 500; i++) {
      const j = Math.floor((i * keys.length) / 500);
      const cliente = criarClienteCep({
        url: "cep3",
        regionais: regional ? regionais : undefined,
        fetch: async (url, opts) => {
          const b = files[url === "cep3" ? 0 : 1 + Number(url.slice(-5, -4))];
          const [, a, z] = /^bytes=(\d+)-(\d+)$/.exec(new Headers(opts.headers).get("Range")!)!;
          bytes += +z - +a + 1;
          calls++;
          return new Response(b.slice(+a, +z + 1), {
            status: 206,
            headers: { "Content-Range": "bytes " + a + "-" + z + "/" + b.length },
          });
        },
      });
      if (mode === "repetido" || mode === "vizinho") {
        const a = bytes,
          r = calls;
        await cliente.buscarCep(keys[j]);
        bytes = a;
        calls = r;
      }
      let key = keys[mode === "vizinho" ? j + 1 : j];
      if (mode === "ausente") {
        let k = j;
        while (+keys[k + 1] === +keys[k] + 1) k++;
        key = String(+keys[k] + 1).padStart(8, "0");
      }
      const result = await cliente.buscarCep(key);
      assert.equal(result?.cep, mode === "ausente" ? undefined : key);
    }
    console.log(mode, regional ? "regional" : "CEP3", bytes / 500, calls / 500);
  }
}
