const tamanho = Bun.file("dist/exists.min.js").size;
if (!tamanho || tamanho >= 1000) throw new Error(`exists.min.js fora do limite: ${tamanho} bytes`);
console.log(`exists.min.js: ${tamanho} bytes`);
