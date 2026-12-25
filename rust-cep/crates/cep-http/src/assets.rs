use cep_core::{DB_UPDATED_AT, VERSION};

pub fn build_root_json() -> String {
    format!(
        r#"{{"name":"cep","version":"{VERSION}","databaseUpdatedAt":"{DB_UPDATED_AT}","endpoints":["/health","/metrics","/stats","/cidades","/cidades/{{ibge}}","/cep/{{cep}}","/cep?ceps=a,b","/cep?prefix=87010","/search?q=paulista&uf=SP","/exists/{{cep}}","/exists?ceps=a,b","/openapi.json","/swagger.json"]}}"#
    )
}

pub fn build_root_html() -> String {
    format!(
        r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>CEP API {VERSION}</title><style>body{{font-family:system-ui,sans-serif;max-width:640px;margin:2rem auto;padding:0 1rem;color:#222}}input,button{{font-size:1rem;padding:.45rem .7rem}}pre{{background:#f4f4f5;padding:1rem;border-radius:6px;overflow:auto}}ul{{padding-left:1.2rem}}a{{color:#0369a1}}</style></head><body><h1>CEP API {VERSION}</h1><p>Base atualizada em: {DB_UPDATED_AT}</p><form onsubmit="event.preventDefault();lookup()"><input id="c" placeholder="01001-001" maxlength="9" required> <button type="submit">Consultar</button></form><pre id="out">Digite um CEP acima.</pre><h2>Endpoints</h2><ul><li><a href="/cep/01001001">/cep/01001001</a></li><li><a href="/cep?prefix=01001&limit=5">/cep?prefix=01001&amp;limit=5</a></li><li><a href="/search?q=Praca+da+Se&uf=SP&limit=5">/search?q=Praca+da+Se&amp;uf=SP&amp;limit=5</a></li><li><a href="/exists/01001001">/exists/01001001</a></li><li><a href="/cidades?uf=PR&ddd=44">/cidades?uf=PR&amp;ddd=44</a></li><li><a href="/cidades/4115200">/cidades/4115200</a></li><li><a href="/stats">/stats</a></li><li><a href="/metrics">/metrics</a></li><li><a href="/health">/health</a></li><li><a href="/openapi.json">/openapi.json</a> (<a href="/swagger.json">/swagger.json</a>)</li></ul><script>async function lookup(){{const c=document.getElementById('c').value.trim();const r=await fetch('/cep/'+encodeURIComponent(c));const t=await r.text();try{{document.getElementById('out').textContent=JSON.stringify(JSON.parse(t),null,2)}}catch{{document.getElementById('out').textContent=t}}}}</script></body></html>"#
    )
}

pub fn build_openapi_json() -> String {
    let prefix = concat!(
        r##"{"openapi":"3.0.3","info":{"title":"CEP API","version":""##,
        env!("CARGO_PKG_VERSION"),
        r##"","description":"Consulta offline de CEPs brasileiros"},"paths":{"##,
        r##""/health":{"get":{"summary":"Status do servidor","responses":{"200":{"description":"OK"}}}},"##,
        r##""/metrics":{"get":{"summary":"Métricas Prometheus","responses":{"200":{"description":"Texto Prometheus"}}}},"##,
        r##""/stats":{"get":{"summary":"Estatísticas da base","responses":{"200":{"description":"Estatísticas","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Stats"}}}}}}},"##,
        r##""/cidades":{"get":{"summary":"Lista ou filtra cidades","parameters":[{"name":"uf","in":"query","schema":{"type":"string"}},{"name":"ddd","in":"query","schema":{"type":"integer"}},{"name":"q","in":"query","schema":{"type":"string"}}],"responses":{"200":{"description":"Lista de cidades","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cidade"}}}}}}}},"##,
        r##""/cidades/{ibge}":{"get":{"summary":"Consulta cidade por código IBGE","parameters":[{"name":"ibge","in":"path","required":true,"schema":{"type":"integer"}}],"responses":{"200":{"description":"Cidade","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Cidade"}}}},"404":{"description":"Não encontrada"}}}},"##,
        r##""/cep/{cep}":{"get":{"summary":"Consulta um CEP","parameters":[{"name":"cep","in":"path","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Encontrado","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Cep"}}}},"400":{"description":"Inválido"},"404":{"description":"Não encontrado"}}}},"##,
        r##""/cep":{"get":{"summary":"Consulta em lote ou por prefixo","parameters":[{"name":"ceps","in":"query","schema":{"type":"string"}},{"name":"prefix","in":"query","schema":{"type":"string"}},{"name":"limit","in":"query","schema":{"type":"integer"}}],"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cep"}}}}},"400":{"description":"Nenhum CEP ou prefixo inválido"}}},"post":{"summary":"Consulta em lote","requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"array","items":{"type":"string"}}},"text/plain":{"schema":{"type":"string"}}}},"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cep"}}}}},"400":{"description":"Nenhum CEP"}}}},"##,
        r##""/search":{"get":{"summary":"Busca textual com filtros","parameters":[{"name":"q","in":"query","schema":{"type":"string"}},{"name":"uf","in":"query","schema":{"type":"string"}},{"name":"ddd","in":"query","schema":{"type":"integer"}},{"name":"cidade","in":"query","schema":{"type":"string"}},{"name":"ibge","in":"query","schema":{"type":"integer"}},{"name":"limit","in":"query","schema":{"type":"integer"}}],"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Cep"}}}}},"400":{"description":"Informe q ou ao menos um filtro"}}}},"##,
        r##""/exists/{cep}":{"get":{"summary":"Verifica existência","parameters":[{"name":"cep","in":"path","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Existe","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Exists"}}}},"400":{"description":"Inválido"},"404":{"description":"Não existe"}}}},"##,
        r##""/exists":{"get":{"summary":"Verifica em lote","parameters":[{"name":"ceps","in":"query","required":true,"schema":{"type":"string"}}],"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Exists"}}}}},"400":{"description":"Nenhum CEP"}}},"post":{"summary":"Verifica em lote","requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"array","items":{"type":"string"}}},"text/plain":{"schema":{"type":"string"}}}},"responses":{"200":{"description":"Lista","content":{"application/json":{"schema":{"type":"array","items":{"$ref":"#/components/schemas/Exists"}}}}},"400":{"description":"Nenhum CEP"}}}},"##,
        r##""/openapi.json":{"get":{"summary":"Schema OpenAPI 3.0.3","responses":{"200":{"description":"Schema JSON"}}}},"##,
        r##""/swagger.json":{"get":{"summary":"Alias de /openapi.json","responses":{"200":{"description":"Schema JSON"}}}}"##,
        r##"},"components":{"schemas":{"##,
        r##""Cep":{"type":"object","properties":{"cep":{"type":"string"},"municipio":{"type":["string","null"]},"uf":{"type":["string","null"]},"codigoIbge":{"type":["integer","null"]},"ddd":{"type":["integer","null"]},"logradouro":{"type":["string","null"]},"bairro":{"type":["string","null"]}}},"##,
        r##""Exists":{"type":"object","properties":{"cep":{"type":"string"},"exists":{"type":"boolean"}}},"##,
        r##""Cidade":{"type":"object","properties":{"codigo":{"type":"integer"},"ibge":{"type":"integer"},"municipio":{"type":"string"},"uf":{"type":"string"},"cepPrefixo":{"type":"string"},"ceps":{"type":"integer"},"ddd":{"type":"integer"}}},"##,
        r##""Stats":{"type":"object","properties":{"version":{"type":"string"},"databaseUpdatedAt":{"type":"string"},"totalCeps":{"type":"integer"},"totalCities":{"type":"integer"},"totalStates":{"type":"integer"},"totalStreets":{"type":"integer"},"totalNeighborhoods":{"type":"integer"},"cepsByState":{"type":"object"},"cepsByCity":{"type":"array","items":{"type":"object"}}}}"##,
        r##"}}}"##
    );
    prefix.to_owned()
}
