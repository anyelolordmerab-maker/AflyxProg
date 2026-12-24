use std::collections::HashMap;
use crate::parser::Expr;
use crate::program::{Block, Item, Program, Statement};
use crate::Span;
pub type SpanKey=(usize,usize);
pub fn span_key(span:Span)->SpanKey{(span.start,span.end)}
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Hash)]
pub struct SymbolId(pub usize);
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum SymbolKind{Parameter,Local}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Symbol{pub id:SymbolId,pub name:String,pub kind:SymbolKind,pub mutable:bool,pub declaration:Span}
#[derive(Debug,Clone,PartialEq,Eq,Default)]
pub struct Resolution{pub symbols:Vec<Symbol>,pub references:HashMap<SpanKey,SymbolId>,pub declarations:HashMap<SpanKey,SymbolId>,pub assignments:HashMap<SpanKey,SymbolId>,pub parameters:HashMap<SpanKey,SymbolId>}
impl Resolution{pub fn symbol(&self,id:SymbolId)->Option<&Symbol>{self.symbols.get(id.0)}}
struct Resolver{result:Resolution,scopes:Vec<HashMap<String,SymbolId>>}
impl Resolver{
 fn new()->Self{Self{result:Resolution::default(),scopes:Vec::new()}}
 fn push_scope(&mut self){self.scopes.push(HashMap::new());}
 fn pop_scope(&mut self){self.scopes.pop();}
 fn declare(&mut self,n:&str,k:SymbolKind,m:bool,s:Span)->Option<SymbolId>{let scope=self.scopes.last_mut()?;if scope.contains_key(n){return None;}let id=SymbolId(self.result.symbols.len());self.result.symbols.push(Symbol{id,name:n.to_owned(),kind:k,mutable:m,declaration:s});scope.insert(n.to_owned(),id);Some(id)}
 fn lookup(&self,n:&str)->Option<SymbolId>{self.scopes.iter().rev().find_map(|s|s.get(n).copied())}
 fn expr(&mut self,e:&Expr){match e{
  Expr::Name(n,s)=>{if let Some(id)=self.lookup(n){self.result.references.insert(span_key(*s),id);}}
  Expr::Call{callee,arguments,..}=>{if !matches!(callee.as_ref(),Expr::Name(..)){self.expr(callee);}for a in arguments{self.expr(a);}}
  Expr::Unary{operand,..}=>self.expr(operand),
  Expr::Binary{left,right,..}=>{self.expr(left);self.expr(right);}
  Expr::Number(..)|Expr::String(..)|Expr::Bool(..)=>{}
 }}
 fn block(&mut self,b:&Block,nested:bool){if nested{self.push_scope();}for st in &b.statements{match st{
  Statement::Let{name,value,mutable,span,..}=>{self.expr(value);if let Some(id)=self.declare(name,SymbolKind::Local,*mutable,*span){self.result.declarations.insert(span_key(*span),id);}}
  Statement::Assign{name,value,span}=>{self.expr(value);if let Some(id)=self.lookup(name){self.result.assignments.insert(span_key(*span),id);}}
  Statement::Return{value,..}=>if let Some(v)=value{self.expr(v);},
  Statement::If{condition,then_branch,else_if_branches,else_branch,..}=>{self.expr(condition);self.block(then_branch,true);for(c,b)in else_if_branches{self.expr(c);self.block(b,true);}if let Some(b)=else_branch{self.block(b,true);}}
  Statement::While{condition,body,..}=>{self.expr(condition);self.block(body,true);}
  Statement::Break{..}|Statement::Continue{..}=>{}
 }}if nested{self.pop_scope();}}
 fn program(mut self,p:&Program)->Resolution{for item in &p.items{match item{
  Item::Function(f)=>{self.push_scope();for p in &f.parameters{if let Some(id)=self.declare(&p.name,SymbolKind::Parameter,false,p.span){self.result.parameters.insert(span_key(p.span),id);}}self.block(&f.body,false);self.pop_scope();}
  Item::Principal(b)=>{self.push_scope();self.block(b,false);self.pop_scope();}
 }}self.result}
}
pub fn resolve(p:&Program)->Resolution{Resolver::new().program(p)}
