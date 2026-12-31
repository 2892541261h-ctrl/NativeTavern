use crate::*;
use rquickjs::{Context, Runtime};
use std::time::{Duration, Instant};

pub fn eval(code: &str, args: V) -> Result<String> {
    let rt = Runtime::new()?;
    rt.set_memory_limit(16 * 1024 * 1024);
    rt.set_max_stack_size(512 * 1024);
    let end = Instant::now() + Duration::from_millis(200);
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > end)));
    let ctx = Context::full(&rt)?;
    ctx.with(|cx| -> Result<String> {
        cx.globals().set("inputJSON", args.to_string())?;
        let value = cx
            .eval::<String, _>(code)
            .map_err(|_| "JavaScript 执行失败、超时或超出资源限制")?;
        if value.len() > 1024 * 1024 {
            return Err("脚本结果过长".into());
        }
        Ok(value)
    })
}
const RE: &str = r#"(()=>{
 const {rules,text,validate}=JSON.parse(inputJSON);
 let output=text;
 for(const r of rules){
 const raw=r.findRegex||r.find;
 const parts=/^\/([\s\S]*)\/([a-z]*)$/.exec(raw);
 const re=parts?new RegExp(parts[1],parts[2]):new RegExp(raw,r.findRegex?'':'g');
 if(validate)continue;
 const replace=String(r.replaceString??r.replace??'').replace(/\{\{match\}\}/gi,()=> '$&');
 if(!r.trimStrings?.length)output=output.replace(re,replace);
 else output=output.replace(re,(...a)=>{
 const named=typeof a[a.length-1]==='object'?a.pop():{};
 const source=a.pop(),offset=a.pop();
 return replace.replace(/\$(\$|&|[0-9]{1,2}|<[^>]+>|\x60|')/g,(all,k)=>{
 if(k==='$')return '$';
 if(k==='\x60')return source.slice(0,offset);
 if(k==="'")return source.slice(offset+a[0].length);
 let v=k==='&'?a[0]:k.startsWith('<')?named[k.slice(1,-1)]:a[Number(k)];
 if(v===undefined)return '';
 for(const x of r.trimStrings)v=v.split(x).join('');
 return v;
 });
 });
 if(output.length>262144)throw Error();
 }
 return output;
})()"#;
pub fn validate(rule: &V) -> Result<()> {
    if s(rule, "findRegex").is_empty() && s(rule, "find").is_empty() {
        return Err("缺少正则表达式".into());
    }
    eval(RE, json!({"rules":[rule],"text":"","validate":true}))?;
    Ok(())
}
pub fn apply(p: &V, stage: &str, role: &str, depth: usize, text: &str) -> Result<String> {
    let place = match role {
        "user" => 1,
        "assistant" => 2,
        "command" => 3,
        "lore" => 5,
        "reasoning" => 6,
        _ => 0,
    };
    let rules: Vec<_> = arr(&p["regex"])
        .iter()
        .filter(|r| {
            if r["disabled"] == true || r["enabled"] == false {
                return false;
            }
            let bound = |k: &str| r[k].as_i64().filter(|v| *v >= 0);
            if bound("minDepth").is_some_and(|n| depth < n as usize)
                || bound("maxDepth").is_some_and(|n| depth > n as usize)
            {
                return false;
            }
            if !s(r, "stage").is_empty() {
                return s(r, "stage") == stage;
            }
            if !arr(&r["placement"]).is_empty() && !arr(&r["placement"]).contains(&json!(place)) {
                return false;
            }
            let display = r["markdownOnly"] == true;
            let prompt = r["promptOnly"] == true;
            match stage {
                "display" => display,
                "context" => prompt,
                "lore" => !display || prompt,
                "input" | "output" | "command" | "reasoning" => !display && !prompt,
                _ => false,
            }
        })
        .collect();
    if rules.is_empty() {
        return Ok(text.into());
    }
    eval(RE, json!({"rules":rules,"text":text}))
}
