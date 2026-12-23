import { Database } from "bun:sqlite";

const db = new Database(Bun.argv[2] ?? "../cep/dados/cep.sqlite", { readonly: true });
const entradas = db
  .query("SELECT municipio, uf, codigo_ibge, ddd FROM catalogo_municipio ORDER BY uf, municipio")
  .values();
db.close();
const catalogo = Object.fromEntries(
  entradas.map(([nome, uf, ibge, ddd]) => [nome + " · " + uf, [ibge, ddd]]),
);
if (Object.keys(catalogo).length !== entradas.length) throw new Error("Município duplicado");
await Bun.write(
  new URL("./municipios.json", import.meta.url),
  JSON.stringify(catalogo, null, 0).replaceAll('],"', '],\n"') + "\n",
);
