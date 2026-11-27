use axum::{routing::post, Json, Router};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct GenpassRequest {
    pub length: usize,
    pub allow_numbers: bool,
    pub allow_lower: bool,
    pub allow_upper: bool,
    pub allow_symbols: bool,
    pub symbols: String,
    pub exclude_similar: bool,
    pub exclude_sequential: bool,
    pub exclude_repeated: bool,
    pub start_with_letter: bool,
}

impl Default for GenpassRequest {
    fn default() -> Self {
        Self {
            length: 8,
            allow_numbers: true,
            allow_lower: true,
            allow_upper: true,
            allow_symbols: true,
            symbols: "!@#".to_string(),
            exclude_similar: true,
            exclude_sequential: true,
            exclude_repeated: true,
            start_with_letter: true,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct GenpassResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn router() -> Router<crate::state::AppState> {
    Router::new().route("/api/genpass/generate", post(generate_password))
}

fn is_sequential(c1: char, c2: char) -> bool {
    if c1.is_ascii_alphanumeric() && c2.is_ascii_alphanumeric() {
        (c1 as i32 - c2 as i32).abs() == 1
    } else {
        false
    }
}

async fn generate_password(Json(req): Json<GenpassRequest>) -> Json<GenpassResponse> {
    let similar: HashSet<char> = ['o', 'O', '0', 'i', 'l', 'I', '1'].into_iter().collect();
    let filter_sim = |chars: &str| -> Vec<char> {
        chars
            .chars()
            .filter(|c| !req.exclude_similar || !similar.contains(c))
            .collect()
    };

    let mut categories: Vec<Vec<char>> = Vec::new();
    if req.allow_lower {
        let v = filter_sim("abcdefghijklmnopqrstuvwxyz");
        if !v.is_empty() {
            categories.push(v);
        }
    }
    if req.allow_upper {
        let v = filter_sim("ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        if !v.is_empty() {
            categories.push(v);
        }
    }
    if req.allow_numbers {
        let v = filter_sim("0123456789");
        if !v.is_empty() {
            categories.push(v);
        }
    }
    if req.allow_symbols && !req.symbols.is_empty() {
        let v = filter_sim(&req.symbols);
        if !v.is_empty() {
            categories.push(v);
        }
    }

    if categories.is_empty() {
        return Json(GenpassResponse {
            success: false,
            password: None,
            error: Some("Select at least one character category.".to_string()),
        });
    }

    let full_pool: Vec<char> = categories.iter().flatten().copied().collect();
    let has_letter = full_pool.iter().any(|c| c.is_ascii_alphabetic());
    let required_count = categories.len().min(req.length);
    let mut rng = rand::thread_rng();

    let mut best_candidate: Option<Vec<char>> = None;
    let mut best_cats_count: isize = -1;

    for _ in 0..2000 {
        let mut pwd: Vec<char> = Vec::with_capacity(req.length);
        let mut inner_attempts = 0;

        while pwd.len() < req.length {
            if inner_attempts > 100 {
                break;
            }
            let c = full_pool[rng.gen_range(0..full_pool.len())];
            let mut valid = true;

            if req.start_with_letter && pwd.is_empty() && has_letter && !c.is_ascii_alphabetic() {
                valid = false;
            }
            if valid && req.exclude_repeated && pwd.contains(&c) && pwd.len() < full_pool.len() {
                valid = false;
            }
            if valid && req.exclude_sequential {
                if let Some(&prev) = pwd.last() {
                    if is_sequential(prev, c) {
                        valid = false;
                    }
                }
            }

            if valid {
                pwd.push(c);
                inner_attempts = 0;
            } else {
                inner_attempts += 1;
            }
        }

        if pwd.len() == req.length {
            let cats_present = categories
                .iter()
                .filter(|cat| pwd.iter().any(|ch| cat.contains(ch)))
                .count();
            if cats_present >= required_count {
                best_candidate = Some(pwd);
                break;
            }
            if (cats_present as isize) > best_cats_count {
                best_cats_count = cats_present as isize;
                best_candidate = Some(pwd);
            }
        }
    }

    match best_candidate {
        Some(chars) => Json(GenpassResponse {
            success: true,
            password: Some(chars.into_iter().collect()),
            error: None,
        }),
        None => Json(GenpassResponse {
            success: false,
            password: None,
            error: Some("Unable to satisfy password constraints.".to_string()),
        }),
    }
}
