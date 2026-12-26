const tamanho = Bun.file("dist/exists.min.js").size;
if (!tamanho || tamanho >= 1000) throw new Error(`exists.min.js fora do limite: ${tamanho} bytes`);
console.log(`exists.min.js: ${tamanho} bytes`);

const range = Bun.file("dist/range.min.js").size;
if (!range || range >= 2048) throw new Error(`range.min.js fora do limite: ${range} bytes`);
console.log(`range.min.js: ${range} bytes`);
