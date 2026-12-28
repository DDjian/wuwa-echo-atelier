use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{io::Read, time::Duration};
use url::Url;

pub struct Client {
    root: String,
    agent: ureq::Agent,
}
pub struct Pending {
    key: String,
    verifier: String,
    pub code: String,
}
impl Client {
    pub fn new(root: &str) -> Result<Self, String> {
        let url = Url::parse(root.trim()).map_err(|_| "请输入 HTTPS 根地址")?;
        if !(url.scheme() == "https"
            || cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
            || url.host().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("仅支持 HTTPS 根地址".into());
        }
        Ok(Self {
            root: format!("{url}echo-atelier/v1"),
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(10))
                .build(),
        })
    }
    fn request(
        &self,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let mut req = self.agent.request(
            if body.is_some() { "POST" } else { "GET" },
            &format!("{}{path}", self.root),
        );
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"))
        }
        let r = if let Some(data) = body {
            req.set("Content-Type", "application/json")
                .send_string(&data.to_string())
        } else {
            req.call()
        }
        .map_err(|e| match e {
            ureq::Error::Status(n, _) => format!("面板服务 HTTP {n}"),
            _ => "无法连接面板服务".into(),
        })?;
        if r.status() != 200 {
            return Err("拒绝重定向或异常响应".into());
        }
        serde_json::from_reader(r.into_reader().take(1 << 20)).map_err(|_| "面板响应无效".into())
    }
    pub fn start(&self) -> Result<Pending, String> {
        let mut bytes = [0; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| "随机源不可用")?;
        let verifier = format!("{:x}", Sha256::digest(bytes));
        let res=self.request("/pair/start",Some(json!({"verifier_hash":format!("{:x}",Sha256::digest(&verifier)),"device":"Windows"})),None)?;
        let code = res["code"]
            .as_str()
            .filter(|c| {
                c.len() == 9 && c.starts_with("EA-") && c[3..].bytes().all(|b| b.is_ascii_digit())
            })
            .ok_or("配对码无效")?;
        Ok(Pending {
            key: res["pair_id"].as_str().ok_or("配对请求无效")?.into(),
            verifier,
            code: code.into(),
        })
    }
    pub fn poll(&self, p: &Pending) -> Result<Option<String>, String> {
        let r = self.request(
            "/pair/poll",
            Some(json!({"pair_id":p.key,"verifier":p.verifier})),
            None,
        )?;
        if r["pending"] == true {
            return Ok(None);
        }
        Ok(Some(
            r["token"]
                .as_str()
                .filter(|t| {
                    t.len() == 43
                        && t.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                })
                .ok_or("授权无效")?
                .into(),
        ))
    }
    pub fn simulate(&self, token: &str, role: u16, body: Value) -> Result<Value, String> {
        let v = self.request(
            &format!("/role/{role}/simulate-swap"),
            Some(body.clone()),
            Some(token),
        )?;
        if v["snapshotMtime"] != body["snapshotMtime"]
            || (!body["branch"].is_null()
                && (v["roleId"] != role || v["effectiveBranch"] != body["branch"]))
        {
            return Err("分支或快照已变化".into());
        }
        Ok(v)
    }
    pub fn fetch(&self, token: &str) -> Result<Value, String> {
        let mut list = self.request("/roles", None, Some(token))?;
        let preview = self.request("/health", None, None).ok().is_some_and(|h| {
            h["capabilities"]
                .as_array()
                .is_some_and(|xs| xs.iter().any(|x| x == "branchPreviewV1"))
        });
        let mut details = json!({});
        for role in list["roles"]
            .as_array()
            .filter(|a| a.len() <= 128)
            .ok_or("角色列表无效")?
        {
            let id = role["roleId"].as_u64().ok_or("角色无效")?;
            let mut detail = self.request(&format!("/role/{id}"), None, Some(token))?;
            if detail["roleId"] != id || detail["snapshotMtime"] != list["snapshotMtime"] {
                return Err("快照已变化，请重新刷新".into());
            }
            if preview {
                let mut variants = json!({});
                for key in detail["supportedBranches"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(2)
                {
                    if key.len() > 48 || detail["effectiveBranch"] == key {
                        continue;
                    }
                    let query = url::form_urlencoded::Serializer::new(String::new())
                        .append_pair("branch", key)
                        .append_pair("snapshotMtime", &list["snapshotMtime"].to_string())
                        .finish();
                    if let Ok(other) =
                        self.request(&format!("/role/{id}?{query}"), None, Some(token))
                    {
                        if other["roleId"] == id
                            && other["effectiveBranch"] == key
                            && other["snapshotMtime"] == list["snapshotMtime"]
                        {
                            variants[key] = other;
                        }
                    }
                }
                detail["variants"] = variants;
            }
            details[id.to_string()] = detail;
        }
        list["details"] = details;
        Ok(list)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roots() {
        for url in [
            "http://example.org",
            "https://u@example.org",
            "https://example.org/path",
            "https://example.org?uid=x",
        ] {
            assert!(Client::new(url).is_err())
        }
    }
    #[test]
    #[ignore = "run via gscore-plugin/loopback.py"]
    fn loopback() {
        let c = Client::new(&std::env::var("ATELIER_LOOPBACK").unwrap()).unwrap();
        let p = c.start().unwrap();
        assert!(c.poll(&p).unwrap().is_none());
        c.request("/simulate", Some(json!({"code":p.code})), None)
            .unwrap();
        let token = c.poll(&p).unwrap().unwrap();
        let data = c.fetch(&token).unwrap();
        let r = crate::Rules::baseline();
        let x = crate::Item {
            role: 1210,
            set: 1,
            cost: 4,
            phantom: false,
            feather: false,
            rows: vec![
                ("攻击".into(), 330),
                ("小攻击".into(), 1500),
                ("暴击".into(), 75),
            ],
        };
        let a = r
            .compare(
                &data["details"]["1210"],
                &x,
                "异相·样本1",
                &Default::default(),
            )
            .unwrap();
        assert!(a[0]["delta"].as_i64().unwrap() > 0 && a[0].to_string().contains("破套"));
        println!("{}", a[0]);
    }
}
