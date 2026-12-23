import { converter } from "../tools/cep2.js";
import { regionalizar } from "../tools/cep3.js";
import { mkdir } from "node:fs/promises";
import { basename } from "node:path";
import { version } from "../package.json";

const arquivo = process.argv[2];
if (!arquivo || !/^cep-[a-f0-9]{20}\.bin$/.test(basename(arquivo)))
  throw new Error("Informe o caminho do arquivo cep-<hash>.bin.");
const bin = Bun.file(arquivo);
const header = await bin.slice(0, 24).arrayBuffer();
const view = new DataView(header);
if (new TextDecoder().decode(header.slice(0, 4)) !== "CEP1" || view.getUint32(4, true) !== bin.size)
  throw new Error("Binário CEP1 inválido.");
const original = await bin.bytes();
const hash = new Bun.CryptoHasher("sha256").update(original).digest("hex");
if (basename(arquivo) !== `cep-${hash.slice(0, 20)}.bin`)
  throw new Error("Hash do arquivo incorreto.");
const total = view.getUint32(8, true).toLocaleString("pt-BR");
const dados = await regionalizar(await converter(original));
const nome =
  "cep3-" + new Bun.CryptoHasher("sha256").update(dados).digest("hex").slice(0, 20) + ".bin";
const outdir = ".pages";
await mkdir(outdir, { recursive: true });
const build = await Bun.build({
  entrypoints: ["site/main.ts"],
  target: "browser",
  minify: true,
  outdir,
});
if (!build.success) throw new AggregateError(build.logs, "Falha ao compilar a demo");
const geracao = new Date();
const horario = new Intl.DateTimeFormat("pt-BR", {
  timeZone: "America/Sao_Paulo",
  dateStyle: "short",
  timeStyle: "medium",
});
const html = (await Bun.file("site/index.html").text())
  .replace("./main.js", `./main.js?v=${build.outputs[0].hash}`)
  .replace(
    "./style.css",
    `./style.css?v=${Bun.hash(await Bun.file("site/style.css").bytes()).toString(16)}`,
  )
  .replace("$INSTANTE", geracao.toISOString())
  .replace("$HORARIO", horario.format(geracao))
  .replaceAll("$VERSAO", version)
  .replaceAll("$BIN", nome)
  .replaceAll("$TOTAL", total);
await Bun.write(`${outdir}/index.html`, html);
await Bun.write(`${outdir}/${nome}`, dados);
await Bun.write(`${outdir}/.nojekyll`, "");
for (const arquivo of ["style.css", "marca.svg"])
  await Bun.write(`${outdir}/${arquivo}`, Bun.file(`site/${arquivo}`));
const fonte = "node_modules/@fontsource-variable/manrope";
await Bun.write(
  `${outdir}/manrope.woff2`,
  Bun.file(`${fonte}/files/manrope-latin-wght-normal.woff2`),
);
await Bun.write(`${outdir}/manrope-license.txt`, Bun.file(`${fonte}/LICENSE`));
