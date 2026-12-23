import { criarClienteCep, type Endereco, type Municipio } from "../src/index.js";

function el<T extends HTMLElement = HTMLElement>(id: string) {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Elemento ausente: ${id}`);
  return node as T;
}
const cliente = criarClienteCep({ url: document.body.dataset.bin ?? "" });
const cep = el<HTMLInputElement>("cep");
const municipio = el<HTMLInputElement>("municipio");
const bairro = el<HTMLInputElement>("bairro");
const via = el<HTMLInputElement>("via");
const mensagem = el("mensagem");
const lista = el("lista");
const resultado = el("resultado");
const formatar = (s: string) => s.replace(/^(\d{5})(\d+)/, "$1-$2");
const cidadeUf = (c: Municipio) => `${c.municipio} · ${c.uf}`;

function mostrar(r: Endereco) {
  el("codigo").textContent = formatar(r.cep);
  el("rua").textContent = r.logradouro || r.municipio;
  el("local").textContent = [r.bairro, r.logradouro ? cidadeUf(r) : r.uf]
    .filter(Boolean)
    .join(" · ");
  el("trecho").textContent = r.complemento ?? "";
  resultado.hidden = false;
}

function opcao(texto: string, acao: () => void) {
  const b = document.createElement("button");
  b.textContent = texto;
  b.onclick = acao;
  lista.append(b);
}
let revisao = 0;
let timer: ReturnType<typeof setTimeout>;
function limpar() {
  clearTimeout(timer);
  lista.replaceChildren();
  mensagem.textContent = "";
  resultado.hidden = true;
  return ++revisao;
}
function consultar(acao: (id: number) => Promise<void>, atraso = 0) {
  const id = limpar();
  timer = setTimeout(async () => {
    mensagem.textContent = "Consultando…";
    try {
      await acao(id);
    } catch {
      if (id === revisao) {
        mensagem.textContent = "Não foi possível carregar os dados.";
        opcao("Tentar novamente", () => consultar(acao));
      }
    }
  }, atraso);
}

function buscarCep(valor: string) {
  const n = valor.replace(/\D/g, "").slice(0, 8);
  if (cep.value !== formatar(n)) cep.value = formatar(n);
  el("limpar").hidden = !n;
  if (!n) {
    limpar();
    return;
  }
  consultar(
    async (id) => {
      if (n.length === 8) {
        const r = await cliente.buscarCep(n);
        if (id !== revisao) return;
        mensagem.textContent = r ? "" : "CEP não encontrado.";
        if (r) mostrar(r);
      } else {
        const sugestoes = await cliente.sugerirCeps(n, 5);
        if (id !== revisao) return;
        mensagem.textContent = sugestoes.length ? "Sugestões" : "Nenhum CEP com esse início.";
        for (const r of sugestoes)
          opcao(`${formatar(r.cep)} · ${cidadeUf(r)}`, () => buscarCep(r.cep));
      }
    },
    n.length === 8 ? 0 : 160,
  );
}
cep.oninput = () => buscarCep(cep.value);
cep.onfocus = () => cep.select();
el("limpar").onclick = () => {
  buscarCep("");
  cep.focus();
};
for (const botao of document.querySelectorAll<HTMLButtonElement>("[data-cep]")) {
  botao.onclick = () => buscarCep(botao.dataset.cep ?? "");
}

function modo(inversa: boolean) {
  limpar();
  el("por-cep").hidden = inversa;
  el("por-endereco").hidden = !inversa;
  el("direta").setAttribute("aria-pressed", String(!inversa));
  el("inversa").setAttribute("aria-pressed", String(inversa));
}
el("direta").onclick = () => {
  modo(false);
  buscarCep(cep.value);
};
el("inversa").onclick = () => {
  modo(true);
  municipio.focus();
};

const chave = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
async function localizar(valor: string) {
  const cidades = await cliente.buscarMunicipios(valor, 25);
  const q = chave(valor);
  const cidade =
    cidades.find((c) => chave(cidadeUf(c)) === q) ??
    cidades.find((c) => chave(c.municipio) === q) ??
    (cidades.length === 1 ? cidades[0] : undefined);
  return { cidades, cidade };
}
function opcoes(id: string, nomes: string[]) {
  el(id).replaceChildren(...nomes.map((n) => new Option(n, n)));
}
municipio.oninput = () => {
  bairro.value = "";
  el("bairros").replaceChildren();
  const valor = municipio.value.trim();
  if (valor.length < 2) {
    limpar();
    el("cidades").replaceChildren();
    return;
  }
  consultar(async (id) => {
    const { cidades, cidade } = await localizar(valor);
    if (id !== revisao) return;
    opcoes("cidades", cidades.map(cidadeUf));
    mensagem.textContent = cidades.length ? "" : "Município não encontrado.";
    if (cidade) {
      const nomes = await cliente.listarBairros(cidade);
      if (id === revisao)
        opcoes(
          "bairros",
          nomes.sort((a, b) => a.localeCompare(b, "pt-BR")),
        );
    }
  }, 180);
};
via.oninput = bairro.oninput = () => {
  limpar();
};
el("por-endereco").onsubmit = (event) => {
  event.preventDefault();
  consultar(async (id) => {
    const { cidade } = await localizar(municipio.value);
    if (id !== revisao) return;
    if (!cidade) {
      mensagem.textContent = "Escolha uma cidade com UF na lista.";
      return;
    }
    municipio.value = cidadeUf(cidade);
    const resultados = await cliente.buscarEndereco({
      ...cidade,
      bairro: bairro.value.trim() || undefined,
      logradouro: via.value,
    });
    if (id !== revisao) return;
    mensagem.textContent = resultados.length
      ? "Selecione um endereço."
      : "Nenhum endereço encontrado. Confira os campos.";
    if (resultados[0]) mostrar(resultados[0]);
    for (const r of resultados) {
      opcao(
        [formatar(r.cep), r.logradouro, r.bairro, r.complemento].filter(Boolean).join(" · "),
        () => {
          modo(false);
          cep.value = formatar(r.cep);
          el("limpar").hidden = false;
          mostrar(r);
        },
      );
    }
  });
};

let aviso: ReturnType<typeof setTimeout>;
for (const botao of document.querySelectorAll<HTMLButtonElement>("[data-copy]")) {
  botao.onclick = async () => {
    const toast = document.querySelector<HTMLElement>(".toast");
    if (!toast) return;
    try {
      const texto = el(botao.dataset.copy ?? "").textContent ?? "";
      await navigator.clipboard.writeText(texto);
      toast.textContent = "Copiado!";
    } catch {
      toast.textContent = "Selecione o texto para copiar.";
    }
    toast.hidden = false;
    clearTimeout(aviso);
    aviso = setTimeout(() => {
      toast.hidden = true;
    }, 2000);
  };
}
buscarCep(cep.value);
