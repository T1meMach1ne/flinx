use crate::QuickUtilityResult;
use base64::Engine;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptPreset {
    pub title: String,
    pub keyword: String,
    pub shell: String,
    pub script: String,
    pub description: String,
    pub mode: String,
}

pub fn script_presets() -> Vec<ScriptPreset> {
    vec![
        ScriptPreset {
            title: "Ping 主机连通性".to_string(),
            keyword: "ping".to_string(),
            shell: "powershell".to_string(),
            script: "ping -n 4 {{arg}}".to_string(),
            description: "示例：ping 8.8.8.8".to_string(),
            mode: "text".to_string(),
        },
        ScriptPreset {
            title: "DNS 域名解析查询".to_string(),
            keyword: "dns".to_string(),
            shell: "powershell".to_string(),
            script: "Resolve-DnsName -Name '{{arg}}' | Format-Table Name,Type,IPAddress -AutoSize".to_string(),
            description: "示例：dns github.com".to_string(),
            mode: "text".to_string(),
        },
        ScriptPreset {
            title: "HTTP 响应头检测".to_string(),
            keyword: "curlhead".to_string(),
            shell: "powershell".to_string(),
            script: "(Invoke-WebRequest -Uri '{{arg}}' -Method Head -TimeoutSec 8).Headers".to_string(),
            description: "示例：curlhead https://example.com".to_string(),
            mode: "text".to_string(),
        },
        ScriptPreset {
            title: "Git 最近 N 条提交".to_string(),
            keyword: "gitlog".to_string(),
            shell: "powershell".to_string(),
            script: "git log -n {{arg}} --oneline --decorate".to_string(),
            description: "示例：gitlog 10（需配置工作目录）".to_string(),
            mode: "text".to_string(),
        },
        ScriptPreset {
            title: "查找大文件 (>100MB)".to_string(),
            keyword: "bigfiles".to_string(),
            shell: "powershell".to_string(),
            script: "Get-ChildItem -Path '{{arg}}' -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 100MB } | Sort-Object Length -Descending | Select-Object -First 15 FullName, @{N='MB';E={[math]::Round($_.Length/1MB,1)}}".to_string(),
            description: "示例：bigfiles D:\\Downloads".to_string(),
            mode: "text".to_string(),
        },
        ScriptPreset {
            title: "[插件] 本机网卡与 IP 列表".to_string(),
            keyword: "netip".to_string(),
            shell: "powershell".to_string(),
            script: "$items = Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -ne '127.0.0.1' } | ForEach-Object { @{ title=$_.IPAddress; subtitle=$_.InterfaceAlias; arg=$_.IPAddress; action='copy'; badge='IPv4' } }; @{ items=@($items) } | ConvertTo-Json -Depth 4 -Compress".to_string(),
            description: "Script Filter 插件示例：返回可搜索、回车复制的本机网卡列表".to_string(),
            mode: "script_filter".to_string(),
        },
        ScriptPreset {
            title: "[插件] 环境变量速查".to_string(),
            keyword: "envlist".to_string(),
            shell: "powershell".to_string(),
            script: "$q='{{arg}}'.ToLower(); $items = Get-ChildItem Env: | Where-Object { !$q -or $_.Name.ToLower().Contains($q) -or $_.Value.ToLower().Contains($q) } | Select-Object -First 50 | ForEach-Object { @{ title=$_.Name; subtitle=$_.Value; arg=$_.Value; action='copy'; badge='ENV' } }; @{ items=@($items) } | ConvertTo-Json -Depth 4 -Compress".to_string(),
            description: "Script Filter 插件示例：输入 envlist path 检索并回车复制环境变量值".to_string(),
            mode: "script_filter".to_string(),
        },
        ScriptPreset {
            title: "[插件] SSH 主机速连".to_string(),
            keyword: "ssh".to_string(),
            shell: "powershell".to_string(),
            script: "$q='{{arg}}'.ToLower(); $cfg=Join-Path $env:USERPROFILE '.ssh\\config'; $items=@(); if(Test-Path $cfg){ $cur=$null; $all=@(); foreach($line in (Get-Content $cfg -ErrorAction SilentlyContinue)){ $t=$line.Trim(); if(!$t -or $t.StartsWith('#')){ continue }; if($t -match '^(?i)Host\\s+(.+)$'){ if($cur){ $all+=$cur }; $cur=@{ host=$Matches[1].Trim(); hostname=''; user='' } } elseif($cur -and $t -match '^(?i)HostName\\s+(.+)$'){ $cur.hostname=$Matches[1].Trim() } elseif($cur -and $t -match '^(?i)User\\s+(.+)$'){ $cur.user=$Matches[1].Trim() } }; if($cur){ $all+=$cur }; foreach($h in $all){ foreach($alias in ($h.host -split '\\s+')){ if(!$alias -or $alias -match '[*?]'){ continue }; $addr=if($h.hostname){ $h.hostname }else{ $alias }; $sub=if($h.user){ \"$($h.user)@$addr\" }else{ $addr }; if(!$q -or $alias.ToLower().Contains($q) -or $sub.ToLower().Contains($q)){ $items+=@{ title=$alias; subtitle=$sub; arg=\"ssh $alias\"; action='copy'; badge='SSH'; secondary_action='copy'; secondary_arg=$addr; secondary_label='复制主机地址' } } } } }; @{ items=@($items | Select-Object -First 50) } | ConvertTo-Json -Depth 4 -Compress".to_string(),
            description: "解析 ~/.ssh/config 主机列表，回车复制 ssh 命令，Shift+Enter 复制主机地址".to_string(),
            mode: "script_filter".to_string(),
        },
        ScriptPreset {
            title: "[插件] Git 分支速查".to_string(),
            keyword: "gitb".to_string(),
            shell: "powershell".to_string(),
            script: "$q='{{arg}}'.ToLower(); $items=@(); try{ $lines=& git branch --format='%(refname:short)|%(HEAD)|%(committerdate:relative)' 2>$null; if($LASTEXITCODE -eq 0 -and $lines){ foreach($line in $lines){ $p=$line -split '\\|',3; $name=$p[0].Trim(); if(!$name){ continue }; $isCur=($p.Length -gt 1 -and $p[1].Trim() -eq '*'); $rel=if($p.Length -gt 2){ $p[2].Trim() }else{ '' }; if(!$q -or $name.ToLower().Contains($q)){ $items+=@{ title=$name; subtitle=$(if($isCur){ \"当前分支 · $rel\" }else{ $rel }); arg=\"git checkout $name\"; action='copy'; badge=$(if($isCur){ 'HEAD' }else{ 'GIT' }); secondary_action='copy'; secondary_arg=$name; secondary_label='复制分支名' } } } } }catch{}; @{ items=@($items | Select-Object -First 50) } | ConvertTo-Json -Depth 4 -Compress".to_string(),
            description: "列出工作目录 Git 分支（需配置工作目录），回车复制 checkout 命令，Shift+Enter 复制分支名".to_string(),
            mode: "script_filter".to_string(),
        },
        ScriptPreset {
            title: "[插件] Docker 容器列表".to_string(),
            keyword: "dockerps".to_string(),
            shell: "powershell".to_string(),
            script: "$q='{{arg}}'.ToLower(); $items=@(); if(!(Get-Command docker -ErrorAction SilentlyContinue)){ $items+=@{ title='未检测到 Docker CLI'; subtitle='请确认已安装 Docker 并将其加入 PATH'; arg='docker ps'; action='copy'; badge='提示' } }else{ $lines=& docker ps --format \"{{.ID}}`t{{.Names}}`t{{.Image}}`t{{.Status}}\" 2>&1; if($LASTEXITCODE -ne 0){ $items+=@{ title='Docker 未运行或无法连接'; subtitle=(($lines | Out-String).Trim() -replace '[\\r\\n]+',' '); arg='docker ps'; action='copy'; badge='提示' } }else{ foreach($line in $lines){ if(!$line){ continue }; $p=$line -split \"`t\",4; if($p.Length -lt 2){ continue }; $id=$p[0]; $name=$p[1]; $img=if($p.Length -gt 2){ $p[2] }else{ '' }; $st=if($p.Length -gt 3){ $p[3] }else{ '' }; if(!$q -or $name.ToLower().Contains($q) -or $id.ToLower().Contains($q) -or $img.ToLower().Contains($q)){ $items+=@{ title=$name; subtitle=\"$id · $img · $st\"; arg=$id; action='copy'; badge='DOCKER'; secondary_action='copy'; secondary_arg=\"docker logs -f $id\"; secondary_label='复制日志命令' } } } } }; @{ items=@($items | Select-Object -First 50) } | ConvertTo-Json -Depth 4 -Compress".to_string(),
            description: "列出运行中的 Docker 容器，回车复制容器 ID，Shift+Enter 复制 docker logs -f 命令".to_string(),
            mode: "script_filter".to_string(),
        },
    ]
}

pub fn script_expects_args(script: &str) -> bool {
    script.contains("{{arg}}")
        || script.contains("{{query}}")
        || script.contains("{{args}}")
        || script.contains("{{1}}")
}

pub fn substitute_script_args(script: &str, raw_args: &str) -> String {
    let trimmed = raw_args.trim();
    let mut out = script
        .replace("{{arg}}", trimmed)
        .replace("{{query}}", trimmed)
        .replace("{{args}}", trimmed);
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    for (idx, tok) in tokens.iter().enumerate() {
        out = out.replace(&format!("{{{{{}}}}}", idx + 1), tok);
    }
    out
}

/// Evaluate zero-prefix developer converters: Timestamp, Cron, JWT, Radix, Bytes, Units, px/rem.
pub fn evaluate_smart_converters(query: &str) -> Vec<QuickUtilityResult> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();

    if let Some(jwt) = try_decode_jwt(q) {
        out.push(jwt);
        return out;
    }

    if let Some(ts) = try_convert_timestamp(q) {
        out.push(ts);
    }

    if let Some(cron) = try_parse_cron_query(q) {
        out.push(cron);
    }

    if let Some(radix) = try_convert_radix(q) {
        out.push(radix);
    }

    if let Some(unit) = try_convert_units(q) {
        out.push(unit);
    }

    out
}

// ---- 1. Zero-Prefix Timestamp Bidirectional Converter ----

fn try_convert_timestamp(q: &str) -> Option<QuickUtilityResult> {
    // 10-digit seconds or 13-digit milliseconds Unix timestamp within sensible 2000..=2100 range
    if (q.len() == 10 || q.len() == 13) && q.chars().all(|c| c.is_ascii_digit()) {
        let num: i64 = q.parse().ok()?;
        let dt_utc = if q.len() == 13 {
            if !(946_684_800_000..=4_102_444_800_000).contains(&num) {
                return None;
            }
            Utc.timestamp_millis_opt(num).single()?
        } else {
            if !(946_684_800..=4_102_444_800).contains(&num) {
                return None;
            }
            Utc.timestamp_opt(num, 0).single()?
        };
        let dt_local: DateTime<Local> = dt_utc.into();
        let diff = Utc::now().signed_duration_since(dt_utc);
        let rel = format_relative_delta(diff);
        return Some(QuickUtilityResult {
            label: format!("时间戳解析 ({})", if q.len() == 13 { "毫秒" } else { "秒" }),
            value: dt_local.format("%Y-%m-%d %H:%M:%S").to_string(),
            subtitle: Some(format!("UTC {} · {}", dt_utc.format("%Y-%m-%dT%H:%M:%SZ"), rel)),
        });
    }

    // Date string -> Unix timestamp
    if q.len() >= 10 && q.len() <= 32 && q.as_bytes().get(4) == Some(&b'-') {
        if let Ok(dt) = DateTime::parse_from_rfc3339(q) {
            return Some(QuickUtilityResult {
                label: "ISO 时间 → Unix 时间戳".to_string(),
                value: dt.timestamp().to_string(),
                subtitle: Some(format!("ms: {}", dt.timestamp_millis())),
            });
        }
        let parsed_local = NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M:%S")
            .or_else(|_| NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M"))
            .or_else(|_| {
                NaiveDate::parse_from_str(q, "%Y-%m-%d")
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
            })
            .ok()?;
        let local_dt = Local.from_local_datetime(&parsed_local).single()?;
        return Some(QuickUtilityResult {
            label: "本地日期 → Unix 时间戳".to_string(),
            value: local_dt.timestamp().to_string(),
            subtitle: Some(format!(
                "ms: {} · UTC {}",
                local_dt.timestamp_millis(),
                local_dt.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%SZ")
            )),
        });
    }
    None
}

fn format_relative_delta(diff: Duration) -> String {
    let secs = diff.num_seconds();
    let abs = secs.unsigned_abs();
    let suffix = if secs >= 0 { "前" } else { "后" };
    if abs < 60 {
        format!("{abs} 秒{suffix}")
    } else if abs < 3600 {
        format!("{} 分钟{suffix}", abs / 60)
    } else if abs < 86_400 {
        format!("{} 小时{suffix}", abs / 3600)
    } else {
        format!("{} 天{suffix}", abs / 86_400)
    }
}

// ---- 2. Local Offline JWT Decoder ----

fn try_decode_jwt(q: &str) -> Option<QuickUtilityResult> {
    if !q.starts_with("eyJ") || q.len() < 30 {
        return None;
    }
    let parts: Vec<&str> = q.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let decode_part = |seg: &str| -> Option<serde_json::Value> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(seg)
            .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(seg))
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    };

    let header = decode_part(parts[0])?;
    let payload = decode_part(parts[1])?;
    let alg = header
        .get("alg")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");

    let mut summary_parts = vec![format!("alg={alg}")];
    if let Some(sub) = payload.get("sub").and_then(|v| v.as_str()) {
        summary_parts.push(format!("sub={sub}"));
    }
    if let Some(iss) = payload.get("iss").and_then(|v| v.as_str()) {
        summary_parts.push(format!("iss={iss}"));
    }
    if let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) {
        if let Some(dt_utc) = Utc.timestamp_opt(exp, 0).single() {
            let dt_local: DateTime<Local> = dt_utc.into();
            let now = Utc::now();
            let status = if now > dt_utc {
                format!("已过期 ({})", format_relative_delta(now - dt_utc))
            } else {
                format!("有效 ({})", format_relative_delta(now - dt_utc))
            };
            summary_parts.push(format!("exp={} {}", dt_local.format("%Y-%m-%d %H:%M"), status));
        }
    }

    let combined = serde_json::json!({
        "header": header,
        "payload": payload,
    });
    let pretty = serde_json::to_string_pretty(&combined).ok()?;
    Some(QuickUtilityResult {
        label: "JWT 本地解码 (零联网)".to_string(),
        value: pretty,
        subtitle: Some(summary_parts.join(" · ")),
    })
}

// ---- 3. Pure Rust 5-Field Cron Expression Parser ----

fn try_parse_cron_query(q: &str) -> Option<QuickUtilityResult> {
    let lower = q.to_lowercase();
    let expr = if let Some(rest) = lower.strip_prefix("cron ") {
        rest.trim()
    } else {
        // Also support bare 5-field cron if it contains '*' or '/'
        let fields: Vec<&str> = q.split_whitespace().collect();
        if fields.len() == 5 && (q.contains('*') || q.contains('/')) {
            q
        } else {
            return None;
        }
    };

    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }

    let mins = parse_cron_field(fields[0], 0, 59)?;
    let hours = parse_cron_field(fields[1], 0, 23)?;
    let doms = parse_cron_field(fields[2], 1, 31)?;
    let months = parse_cron_field(fields[3], 1, 12)?;
    let dows = parse_cron_field(fields[4], 0, 7)?
        .into_iter()
        .map(|d| if d == 7 { 0 } else { d })
        .collect::<Vec<_>>();

    let desc = describe_cron(fields[0], fields[1], fields[2], fields[3], fields[4]);

    // Calculate next 5 occurrences starting from next minute
    let now = Local::now();
    let mut cursor = now
        .with_second(0)
        .and_then(|d| d.with_nanosecond(0))
        .unwrap_or(now)
        + Duration::minutes(1);

    let mut next_runs = Vec::new();
    // Bounded search up to 366 days (~527,040 minutes, stepped smartly by month/day/hour)
    let limit_time = now + Duration::days(366);
    while cursor <= limit_time && next_runs.len() < 5 {
        let mo = cursor.month();
        if !months.contains(&mo) {
            // Jump to first day of next month
            let (ny, nm) = if mo == 12 {
                (cursor.year() + 1, 1)
            } else {
                (cursor.year(), mo + 1)
            };
            if let Some(nd) = NaiveDate::from_ymd_opt(ny, nm, 1)
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .and_then(|ndt| Local.from_local_datetime(&ndt).earliest())
            {
                cursor = nd;
                continue;
            }
            break;
        }

        let dom = cursor.day();
        let dow = cursor.weekday().num_days_from_sunday();
        let dom_wild = fields[2] == "*";
        let dow_wild = fields[4] == "*";
        let day_ok = if !dom_wild && !dow_wild {
            doms.contains(&dom) || dows.contains(&dow)
        } else {
            doms.contains(&dom) && dows.contains(&dow)
        };
        if !day_ok {
            cursor = (cursor + Duration::days(1))
                .with_hour(0)
                .and_then(|d| d.with_minute(0))
                .unwrap_or(cursor + Duration::days(1));
            continue;
        }

        let hr = cursor.hour();
        if !hours.contains(&hr) {
            cursor = (cursor + Duration::hours(1))
                .with_minute(0)
                .unwrap_or(cursor + Duration::hours(1));
            continue;
        }

        let mn = cursor.minute();
        if mins.contains(&mn) {
            next_runs.push(cursor.format("%m-%d %H:%M").to_string());
        }
        cursor += Duration::minutes(1);
    }

    Some(QuickUtilityResult {
        label: format!("Cron 表达式 · {expr}"),
        value: desc,
        subtitle: Some(if next_runs.is_empty() {
            "未来一年内无匹配执行时间".to_string()
        } else {
            format!("接下来 5 次: {}", next_runs.join(" · "))
        }),
    })
}

fn parse_cron_field(field: &str, min: u32, max: u32) -> Option<Vec<u32>> {
    let mut vals = Vec::new();
    for part in field.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let (range_part, step) = if let Some((l, r)) = part.split_once('/') {
            let s: u32 = r.parse().ok()?;
            if s == 0 {
                return None;
            }
            (l, s)
        } else {
            (part, 1)
        };

        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            let sa: u32 = a.parse().ok()?;
            let eb: u32 = b.parse().ok()?;
            if sa > eb || sa < min || eb > max {
                return None;
            }
            (sa, eb)
        } else {
            let single: u32 = range_part.parse().ok()?;
            if single < min || single > max {
                return None;
            }
            (single, if part.contains('/') { max } else { single })
        };

        let mut v = start;
        while v <= end {
            if !vals.contains(&v) {
                vals.push(v);
            }
            v = v.saturating_add(step);
        }
    }
    if vals.is_empty() {
        None
    } else {
        vals.sort();
        Some(vals)
    }
}

fn describe_cron(min: &str, hour: &str, dom: &str, month: &str, dow: &str) -> String {
    if min == "*" && hour == "*" && dom == "*" && month == "*" && dow == "*" {
        return "每分钟执行一次".to_string();
    }
    if let Some(step) = min.strip_prefix("*/") {
        if hour == "*" && dom == "*" && month == "*" && dow == "*" {
            return format!("每 {step} 分钟执行一次");
        }
    }
    if let Some(step) = hour.strip_prefix("*/") {
        if dom == "*" && month == "*" && dow == "*" {
            return format!("每 {step} 小时的第 {min} 分执行");
        }
    }
    let day_desc = if dow == "1-5" && dom == "*" {
        "每个工作日(周一至周五)".to_string()
    } else if dow == "0,6" || dow == "6,0" || dow == "6-7" {
        "每个周末".to_string()
    } else if dow != "*" {
        format!("每周({dow})")
    } else if dom != "*" {
        format!("每月 {dom} 日")
    } else {
        "每天".to_string()
    };
    let time_desc = if hour != "*" && min != "*" && hour.chars().all(|c| c.is_ascii_digit()) && min.chars().all(|c| c.is_ascii_digit()) {
        format!("{:02}:{:02}", hour.parse::<u32>().unwrap_or(0), min.parse::<u32>().unwrap_or(0))
    } else {
        format!("时({hour}) 分({min})")
    };
    let month_prefix = if month != "*" {
        format!("{month} 月 ")
    } else {
        String::new()
    };
    format!("{month_prefix}{day_desc} {time_desc} 执行")
}

// ---- 4. Radix Converter (HEX / BIN / OCT / DEC) ----

fn try_convert_radix(q: &str) -> Option<QuickUtilityResult> {
    let lower = q.trim().to_lowercase();

    // Explicit `255 to hex` / `0xff to bin` / `0b1010 to dec`
    if let Some((lhs, rhs)) = lower.split_once(" to ") {
        let target = rhs.trim();
        if matches!(target, "hex" | "bin" | "oct" | "dec") {
            let val = parse_radix_int(lhs.trim())?;
            let primary = match target {
                "hex" => format!("0x{:X}", val),
                "bin" => format!("0b{:b}", val),
                "oct" => format!("0o{:o}", val),
                _ => val.to_string(),
            };
            return Some(QuickUtilityResult {
                label: format!("进制转换 ({})", target.to_uppercase()),
                value: primary,
                subtitle: Some(format!(
                    "DEC {} · HEX 0x{:X} · BIN 0b{:b} · OCT 0o{:o}",
                    val, val, val, val
                )),
            });
        }
    }

    // Bare binary/octal/hex literal without math operators
    if !lower.contains(' ')
        && (lower.starts_with("0b") || lower.starts_with("0o") || lower.starts_with("0x"))
    {
        let val = parse_radix_int(&lower)?;
        return Some(QuickUtilityResult {
            label: format!("进制解析 {q}"),
            value: val.to_string(),
            subtitle: Some(format!("HEX 0x{:X} · BIN 0b{:b} · OCT 0o{:o}", val, val, val)),
        });
    }
    None
}

fn parse_radix_int(s: &str) -> Option<u64> {
    let s = s.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix("0x") {
        u64::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = s.strip_prefix("0b") {
        u64::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = s.strip_prefix("0o") {
        u64::from_str_radix(oct, 8).ok()
    } else {
        s.parse::<u64>().ok()
    }
}

// ---- 5. Byte / CSS px-rem / Length / Weight / Temperature Converter ----

fn try_convert_units(q: &str) -> Option<QuickUtilityResult> {
    let lower = q.trim().to_lowercase();

    // Parse `<num><unit> to <target_unit> [optional_root]`
    let (lhs, rhs) = if let Some(pair) = lower.split_once(" to ") {
        pair
    } else if let Some(pair) = lower.split_once(" in ") {
        pair
    } else {
        // Bare byte size like `128mb` or `2.5gb`
        let (val, unit) = split_num_unit(&lower)?;
        if let Some(bytes) = to_bytes(val, unit) {
            let kb = bytes / 1024.0;
            let mb = kb / 1024.0;
            let gb = mb / 1024.0;
            return Some(QuickUtilityResult {
                label: format!("字节换算 {q}"),
                value: format!("{:.0} B", bytes),
                subtitle: Some(format!(
                    "{} KB · {} MB · {} GB",
                    fmt_clean(kb),
                    fmt_clean(mb),
                    fmt_clean(gb)
                )),
            });
        }
        return None;
    };

    let (val, from_unit) = split_num_unit(lhs.trim())?;
    let rhs_tokens: Vec<&str> = rhs.trim().split_whitespace().collect();
    let to_unit = *rhs_tokens.first()?;
    let root_px: f64 = rhs_tokens
        .get(1)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&v| v > 0.0)
        .unwrap_or(16.0);

    // 1) Byte units
    if let (Some(bytes), Some(div)) = (to_bytes(val, from_unit), bytes_per_unit(to_unit)) {
        let res = bytes / div;
        return Some(QuickUtilityResult {
            label: format!("存储单位换算 ({from_unit} → {to_unit})"),
            value: format!("{} {}", fmt_clean(res), to_unit.to_uppercase()),
            subtitle: Some(format!("= {:.0} Bytes", bytes)),
        });
    }

    // 2) CSS px <-> rem
    if from_unit == "px" && to_unit == "rem" {
        let res = val / root_px;
        return Some(QuickUtilityResult {
            label: format!("CSS 换算 (root = {}px)", fmt_clean(root_px)),
            value: format!("{}rem", fmt_clean(res)),
            subtitle: Some(format!("{}px ÷ {}px", fmt_clean(val), fmt_clean(root_px))),
        });
    }
    if from_unit == "rem" && to_unit == "px" {
        let res = val * root_px;
        return Some(QuickUtilityResult {
            label: format!("CSS 换算 (root = {}px)", fmt_clean(root_px)),
            value: format!("{}px", fmt_clean(res)),
            subtitle: Some(format!("{}rem × {}px", fmt_clean(val), fmt_clean(root_px))),
        });
    }

    // 3) Temperature C <-> F <-> K
    if matches!(from_unit, "c" | "°c" | "f" | "°f" | "k")
        && matches!(to_unit, "c" | "°c" | "f" | "°f" | "k")
    {
        let celsius = match from_unit {
            "c" | "°c" => val,
            "f" | "°f" => (val - 32.0) * 5.0 / 9.0,
            "k" => val - 273.15,
            _ => return None,
        };
        let (out_val, sym) = match to_unit {
            "c" | "°c" => (celsius, "°C"),
            "f" | "°f" => (celsius * 9.0 / 5.0 + 32.0, "°F"),
            "k" => (celsius + 273.15, "K"),
            _ => return None,
        };
        return Some(QuickUtilityResult {
            label: "温度换算".to_string(),
            value: format!("{} {sym}", fmt_clean(out_val)),
            subtitle: Some(format!("摄氏 {}°C", fmt_clean(celsius))),
        });
    }

    // 4) Length (meters base)
    if let (Some(fm), Some(tm)) = (meters_per_unit(from_unit), meters_per_unit(to_unit)) {
        let res = val * fm / tm;
        return Some(QuickUtilityResult {
            label: format!("长度换算 ({from_unit} → {to_unit})"),
            value: format!("{} {to_unit}", fmt_clean(res)),
            subtitle: None,
        });
    }

    // 5) Mass (grams base)
    if let (Some(fg), Some(tg)) = (grams_per_unit(from_unit), grams_per_unit(to_unit)) {
        let res = val * fg / tg;
        return Some(QuickUtilityResult {
            label: format!("重量换算 ({from_unit} → {to_unit})"),
            value: format!("{} {to_unit}", fmt_clean(res)),
            subtitle: None,
        });
    }

    None
}

fn split_num_unit(s: &str) -> Option<(f64, &str)> {
    let trimmed = s.trim();
    let idx = trimmed
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
    let num: f64 = trimmed[..idx].trim().parse().ok()?;
    let unit = trimmed[idx..].trim();
    if unit.is_empty() {
        None
    } else {
        Some((num, unit))
    }
}

fn bytes_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "b" | "byte" | "bytes" => Some(1.0),
        "kb" | "kib" => Some(1024.0),
        "mb" | "mib" => Some(1024.0 * 1024.0),
        "gb" | "gib" => Some(1024.0 * 1024.0 * 1024.0),
        "tb" | "tib" => Some(1024.0 * 1024.0 * 1024.0 * 1024.0),
        _ => None,
    }
}

fn to_bytes(val: f64, unit: &str) -> Option<f64> {
    Some(val * bytes_per_unit(unit)?)
}

fn meters_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "mm" => Some(0.001),
        "cm" => Some(0.01),
        "m" => Some(1.0),
        "km" => Some(1000.0),
        "in" | "inch" => Some(0.0254),
        "ft" => Some(0.3048),
        "mi" | "mile" => Some(1609.344),
        _ => None,
    }
}

fn grams_per_unit(unit: &str) -> Option<f64> {
    match unit {
        "mg" => Some(0.001),
        "g" => Some(1.0),
        "kg" => Some(1000.0),
        "oz" => Some(28.349523125),
        "lb" | "lbs" => Some(453.59237),
        _ => None,
    }
}

fn fmt_clean(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.4}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
