use std::process;

static CITIES: &[u8] = include_bytes!("../data/cities.zst");
static NAMES: &[u8] = include_bytes!("../data/names.zst");
static NAMES_INDEX: &[u8] = include_bytes!("../data/names.idx");
static ROWS: &[u8] = include_bytes!("../data/rows.zst");
static ROW_INDEX: &[u8] = include_bytes!("../data/rows.idx");

#[derive(Clone, Copy)]
struct Text { start: u32, len: u32 }
struct City { municipio: Text, uf: Text, ibge: u32, ddd: u8 }
fn varint(data: &[u8], p: &mut usize) -> usize { let mut n=0usize; let mut shift=0; loop { let b=data[*p]; *p+=1; n|=((b&127) as usize)<<shift; if b<128{return n} shift+=7; } }
fn read_text(data:&[u8],p:&mut usize)->Text { let len=varint(data,p);let r=Text{start:*p as u32,len:len as u32};*p+=len;r }
fn text(data:&[u8],r:Text)->&str { std::str::from_utf8(&data[r.start as usize..r.start as usize+r.len as usize]).unwrap() }
fn u32at(data:&[u8],p:usize)->usize{u32::from_le_bytes(data[p..p+4].try_into().unwrap()) as usize}
fn name(id:usize,hood:bool)->Result<String,String>{if id==0{return Ok(String::new())}let street_count=u32at(NAMES_INDEX,0);let hood_count=u32at(NAMES_INDEX,4);let street_chunks=u32at(NAMES_INDEX,8);let hood_chunks=u32at(NAMES_INDEX,12);let (count,_chunks,base)=if hood{(hood_count,hood_chunks,16+(street_chunks+1)*4)}else{(street_count,street_chunks,16)};if id>count{return Err("ID de dicionário inválido".into())}let chunk=(id-1)/16384;let local=(id-1)%16384;let start=u32at(NAMES_INDEX,base+chunk*4);let end=u32at(NAMES_INDEX,base+(chunk+1)*4);let raw=zstd::stream::decode_all(&NAMES[start..end]).map_err(|e|e.to_string())?;let mut p=0;let n=varint(&raw,&mut p);if local>=n{return Err("Índice de nome inválido".into())}let mut prev=Vec::new();for i in 0..n{let common=varint(&raw,&mut p);let len=varint(&raw,&mut p);prev.truncate(common);prev.extend_from_slice(&raw[p..p+len]);p+=len;if i==local{return String::from_utf8(prev).map_err(|e|e.to_string())}}Err("Nome ausente".into())}
fn quote(s:&str)->String{let mut out=String::from("\"");for c in s.chars(){match c{'\"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),'\n'=>out.push_str("\\n"),'\r'=>out.push_str("\\r"),'\t'=>out.push_str("\\t"),c if c<' '=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}out.push('\"');out}
fn run(arg:&str)->Result<(),String>{
 let digits:String=arg.chars().filter(|c|*c!='-').collect();if digits.len()!=8||!digits.bytes().all(|c|c.is_ascii_digit()){return Err("CEP deve ter oito dígitos (hífen opcional)".into())}let cep:usize=digits.parse().unwrap();
 let dict=zstd::stream::decode_all(CITIES).map_err(|e|e.to_string())?;let mut p=0;let count=varint(&dict,&mut p);let mut cities=Vec::with_capacity(count);for _ in 0..count{let municipio=read_text(&dict,&mut p);let uf=read_text(&dict,&mut p);let ibge=varint(&dict,&mut p) as u32;let ddd=dict[p];p+=1;cities.push(City{municipio,uf,ibge,ddd});}
 let bucket=cep/100000;let start=u32at(ROW_INDEX,bucket*4);let end=u32at(ROW_INDEX,(bucket+1)*4);if start==end{return Err("CEP não encontrado".into())}let rows=zstd::stream::decode_all(&ROWS[start..end]).map_err(|e|e.to_string())?;let mut q=0;let mut number=bucket*100000;let mut found=None;let runs=varint(&rows,&mut q);for _ in 0..runs{let city=varint(&rows,&mut q);let count=varint(&rows,&mut q);for _ in 0..count{number+=varint(&rows,&mut q);let street=varint(&rows,&mut q);let hood=varint(&rows,&mut q);if number==cep{found=Some((city,street,hood));break}if number>cep{break}}if found.is_some()||number>cep{break}}
 let (ci,si,hi)=found.ok_or("CEP não encontrado")?;let c=&cities[ci-1];let logradouro=if si==0{"null".to_owned()}else{quote(&name(si,false)?)};let bairro=if hi==0{"null".to_owned()}else{quote(&name(hi,true)?)};println!("{{\"cep\":{},\"municipio\":{},\"uf\":{},\"codigoIbge\":{},\"ddd\":{},\"logradouro\":{},\"bairro\":{}}}",quote(&digits),quote(text(&dict,c.municipio)),quote(text(&dict,c.uf)),c.ibge,c.ddd,logradouro,bairro);Ok(())
}
fn main(){let arg=std::env::args().nth(1).unwrap_or_default();if let Err(e)=run(&arg){eprintln!("{e}");process::exit(1)}}
