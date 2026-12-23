import { regionalizar } from "./cep3.js";
import { converter } from "./cep2.js";
import { writeFile } from "node:fs/promises";

const [entrada, saida] = Bun.argv.slice(2);
if (!entrada || !saida) throw new Error("Informe o arquivo de entrada e um novo caminho de saída.");
const origem = await Bun.file(entrada).bytes();
const dados = await regionalizar(await converter(origem));
await writeFile(saida, dados, { flag: "wx" });
console.log(saida, dados.length);
