//! Small backtracking matcher for the Sublime syntax expressions exercised by structural tests.
//! Expressions outside this supported vocabulary fail explicitly.
use crate::Result;
#[derive(Clone)]enum Expr{Literal(char),Any,Class(Vec<(char,char)>,bool),Digit,Space,Word,Boundary,Start,End,Sequence(Vec<Expr>),Choice(Vec<Expr>),Repeat(Box<Expr>,usize,Option<usize>),Not(Box<Expr>),Behind(Box<Expr>)}
struct Parser{chars:Vec<char>,at:usize}
impl Parser{
 fn peek(&self)->Option<char>{self.chars.get(self.at).copied()}
 fn take(&mut self)->Result<char>{let c=self.peek().ok_or("unterminated regex")?;self.at+=1;Ok(c)}
 fn expr(&mut self)->Result<Expr>{let mut choices=Vec::new();loop{let mut sequence=Vec::new();while !matches!(self.peek(),None|Some(')')|Some('|')){let mut atom=self.atom()?;match self.peek(){Some('*')=>{self.at+=1;atom=Expr::Repeat(Box::new(atom),0,None);},Some('+')=>{self.at+=1;atom=Expr::Repeat(Box::new(atom),1,None);},Some('?')=>{self.at+=1;atom=Expr::Repeat(Box::new(atom),0,Some(1));},Some('{')=>{self.at+=1;let start=self.at;while self.peek().is_some_and(|c|c.is_ascii_digit()){self.at+=1;}let min=self.chars[start..self.at].iter().collect::<String>().parse::<usize>().map_err(|_|"invalid regex repetition")?;let max=if self.peek()==Some(','){self.at+=1;let start=self.at;while self.peek().is_some_and(|c|c.is_ascii_digit()){self.at+=1;}if start==self.at{None}else{Some(self.chars[start..self.at].iter().collect::<String>().parse::<usize>().map_err(|_|"invalid regex repetition")?)}}else{Some(min)};if self.take()?!='}'{return Err("unclosed regex repetition".into());}atom=Expr::Repeat(Box::new(atom),min,max);},_=>{}}sequence.push(atom);}choices.push(Expr::Sequence(sequence));if self.peek()!=Some('|'){break;}self.at+=1;}Ok(Expr::Choice(choices))}
 fn escaped(&mut self)->Result<Expr>{Ok(match self.take()?{'d'=>Expr::Digit,'s'=>Expr::Space,'w'=>Expr::Word,'b'=>Expr::Boundary,'n'=>Expr::Literal('\n'),'r'=>Expr::Literal('\r'),'t'=>Expr::Literal('\t'),c=>Expr::Literal(c)})}
 fn class_char(&mut self)->Result<char>{let c=self.take()?;if c=='\\'{match self.take()?{'t'=>Ok('\t'),'n'=>Ok('\n'),c=>Ok(c)}}else{Ok(c)}}
 fn atom(&mut self)->Result<Expr>{Ok(match self.take()?{'\\'=>self.escaped()?,'^'=>Expr::Start,'$'=>Expr::End,'.'=>Expr::Any,'['=>{let neg=self.peek()==Some('^');if neg{self.at+=1;}let mut ranges=Vec::new();let mut first=true;loop{if self.peek()==Some(']')&&!first{self.at+=1;break;}let c=self.class_char()?;first=false;if self.peek()==Some('-')&&self.chars.get(self.at+1)!=Some(&']'){self.at+=1;let end=self.class_char()?;if c>end{return Err("reversed character range".into());}ranges.push((c,end));}else{ranges.push((c,c));}}Expr::Class(ranges,neg)},'('=>{let mut assertion=0;if self.peek()==Some('?'){self.at+=1;match self.take()?{':'=>{},'!'=>assertion=1,'<'=>{if self.take()?!='='{return Err("unsupported regex lookbehind".into());}assertion=2;},_=>return Err("unsupported regex group".into())}}let expr=self.expr()?;if self.take()?!=')'{return Err("unclosed regex group".into());}match assertion{1=>Expr::Not(Box::new(expr)),2=>Expr::Behind(Box::new(expr)),_=>expr}},')'|'*'|'+'|'?'=>return Err("unexpected regex token".into()),c=>Expr::Literal(c)})}
}
fn word(c:char)->bool{c.is_alphanumeric()||c=='_'}
fn ends(expr:&Expr,input:&[char],at:usize)->Vec<usize>{match expr{
 Expr::Literal(c)=>if input.get(at)==Some(c){vec![at+1]}else{vec![]},
 Expr::Any=>if input.get(at).is_some_and(|c|*c!='\n'){vec![at+1]}else{vec![]},
 Expr::Class(ranges,neg)=>if input.get(at).is_some_and(|c|ranges.iter().any(|(a,b)|a<=c&&c<=b)!=*neg){vec![at+1]}else{vec![]},
 Expr::Digit|Expr::Space|Expr::Word=>if input.get(at).is_some_and(|c|match expr{Expr::Digit=>c.is_ascii_digit(),Expr::Space=>c.is_whitespace(),_=>word(*c)}){vec![at+1]}else{vec![]},
 Expr::Boundary=>if at.checked_sub(1).and_then(|i|input.get(i)).is_some_and(|c|word(*c))!=input.get(at).is_some_and(|c|word(*c)){vec![at]}else{vec![]},
 Expr::Start=>if at==0{vec![at]}else{vec![]},Expr::End=>if at==input.len(){vec![at]}else{vec![]},
 Expr::Sequence(parts)=>{let mut positions=vec![at];for part in parts{positions=positions.into_iter().flat_map(|p|ends(part,input,p)).collect();positions.sort_unstable();positions.dedup();if positions.is_empty(){break;}}positions},
 Expr::Choice(parts)=>parts.iter().flat_map(|part|ends(part,input,at)).collect(),
 Expr::Not(part)=>if ends(part,input,at).is_empty(){vec![at]}else{vec![]},
 Expr::Behind(part)=>if (0..=at).any(|start|ends(part,input,start).contains(&at)){vec![at]}else{vec![]},
 Expr::Repeat(part,min,max)=>{let mut found=if *min==0{vec![at]}else{Vec::new()};let mut positions=vec![at];for count in 1..=max.unwrap_or(input.len()+1){let mut next=Vec::new();for p in positions{next.extend(ends(part,input,p).into_iter().filter(|q|*q!=p));}next.sort_unstable();next.dedup();if next.is_empty(){break;}if count>=*min{found.extend(next.iter().copied());}positions=next;}found}
}}
pub fn matches(pattern:&str,text:&str)->Result<bool>{let mut parser=Parser{chars:pattern.chars().collect(),at:0};let expr=parser.expr()?;if parser.at!=parser.chars.len(){return Err("unparsed regex suffix".into());}Ok(!ends(&expr,&text.chars().collect::<Vec<_>>(),0).is_empty())}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn sigils_do_not_split_identifiers_or_keywords(){
  assert!(matches(r"[a-z_][A-Za-z0-9_'!?-]*","read!? x").unwrap());
  assert!(matches(r"\b(if|then|else|case)\b(?![A-Za-z0-9_'!?-])","if x").unwrap());
  assert!(!matches(r"\b(if|then|else|case)\b(?![A-Za-z0-9_'!?-])","if? x").unwrap());
  assert!(matches(r"[!#%&*+/<=>?@^|~:-]+|\$[!#%&*+/<=>?@^|~:$-]+","!= y").unwrap());
 }
 #[test] fn grouping_escapes_and_repetition_are_checked(){
  assert!(matches(r"(?:ab|c)+[0-9]{2}$","abc42").unwrap());
  assert!(!matches(r"(?:ab|c)+[0-9]{2}$","abc4").unwrap());
  assert!(matches("[unterminated","x").is_err());
  assert!(matches("(?unsupported)","x").is_err());
 }
}
