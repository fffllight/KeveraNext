use super::{
    domain::{MomentPost, MomentPostView, MomentReactionView},
    settings::{
        DEFAULT_COMMENT_PROMPT, DEFAULT_OUTREACH_PROMPT, DEFAULT_POST_PROMPT, DEFAULT_REPLY_PROMPT,
    },
};

const IDENTITY_BUDGET_CHARS: usize = 1200;
const RECENT_POSTS_BUDGET_CHARS: usize = 1500;
const COMMENTS_BUDGET_CHARS: usize = 1500;

fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

fn apply_placeholders(template: &str, name: &str, user_name: &str) -> String {
    template
        .replace("{name}", name)
        .replace("{user}", user_name)
}

pub fn build_post_prompt(
    character_name: &str,
    identity: &str,
    own_recent_posts: &[MomentPost],
    user_name: &str,
    template: Option<&str>,
) -> (String, String) {
    let tpl = template.unwrap_or(DEFAULT_POST_PROMPT);
    let tpl_rendered = apply_placeholders(tpl, character_name, user_name);
    let identity_clean = truncate_chars(identity.trim(), IDENTITY_BUDGET_CHARS);

    let system = format!("你是{character_name}。\n{identity_clean}\n\n{tpl_rendered}");

    let mut user = String::new();
    if !own_recent_posts.is_empty() {
        user.push_str("<own_recent_posts>\n");
        let mut post_lines = String::new();
        for p in own_recent_posts.iter().take(5) {
            post_lines.push_str(&format!("- {}\n", p.body.trim()));
        }
        user.push_str(truncate_chars(&post_lines, RECENT_POSTS_BUDGET_CHARS));
        user.push_str("</own_recent_posts>\n\n");
    }
    user.push_str("以 JSON 返回：{\"body\": \"...\", \"prompt\": \"...\"}");

    (system, user)
}

pub fn build_comment_prompt(
    character_name: &str,
    identity: &str,
    post: &MomentPostView,
    comments: &[MomentReactionView],
    user_name: &str,
    template: Option<&str>,
) -> (String, String) {
    let tpl = template.unwrap_or(DEFAULT_COMMENT_PROMPT);
    let tpl_rendered = apply_placeholders(tpl, character_name, user_name);
    let identity_clean = truncate_chars(identity.trim(), IDENTITY_BUDGET_CHARS);

    let system = format!(
        "你是{character_name}。\n{identity_clean}\n好友（用户）叫{user_name}。\n\n{tpl_rendered}"
    );

    let mut user = format!(
        "<moment>\n作者: {}\n正文: {}\n",
        post.author.name(),
        post.body.trim()
    );
    if let Some(prompt) = &post.image_prompt {
        if !prompt.trim().is_empty() {
            user.push_str(&format!("配图描述: {}\n", prompt.trim()));
        }
    }
    user.push_str("</moment>\n");

    if !comments.is_empty() {
        user.push_str("<comments>\n");
        let mut comment_lines = String::new();
        for c in comments {
            comment_lines.push_str(&format!("{}: {}\n", c.author.name(), c.body.trim()));
        }
        user.push_str(truncate_chars(&comment_lines, COMMENTS_BUDGET_CHARS));
        user.push_str("</comments>\n");
    }

    user.push_str("\n以 JSON 返回：{\"like\": true/false, \"comment\": \"...\"}，不评论时 comment 为空字符串。");

    (system, user)
}

pub fn build_reply_prompt(
    character_name: &str,
    identity: &str,
    post: &MomentPostView,
    target_comment: &MomentReactionView,
    user_name: &str,
    template: Option<&str>,
) -> (String, String) {
    let tpl = template.unwrap_or(DEFAULT_REPLY_PROMPT);
    let tpl_rendered = apply_placeholders(tpl, character_name, user_name);
    let identity_clean = truncate_chars(identity.trim(), IDENTITY_BUDGET_CHARS);

    let system = format!(
        "你是{character_name}。\n{identity_clean}\n好友（用户）叫{user_name}。\n\n{tpl_rendered}"
    );

    let user = format!(
        "<moment>\n作者: {}\n正文: {}\n</moment>\n<target_comment>\n{}: {}\n</target_comment>\n\n请针对上述评论进行回复，只输出评论正文。",
        post.author.name(),
        post.body.trim(),
        target_comment.author.name(),
        target_comment.body.trim(),
    );

    (system, user)
}

pub fn build_banter_prompt(
    character_name: &str,
    identity: &str,
    post: &MomentPostView,
    target_comment: &MomentReactionView,
    user_name: &str,
    template: Option<&str>,
) -> (String, String) {
    build_reply_prompt(
        character_name,
        identity,
        post,
        target_comment,
        user_name,
        template,
    )
}

pub fn build_outreach_prompt(
    character_name: &str,
    identity: &str,
    post: &MomentPostView,
    comments: &[MomentReactionView],
    user_name: &str,
    post_is_users: bool,
    template: Option<&str>,
) -> (String, String) {
    let tpl = template.unwrap_or(DEFAULT_OUTREACH_PROMPT);
    let tpl_rendered = apply_placeholders(tpl, character_name, user_name);
    let identity_clean = truncate_chars(identity.trim(), IDENTITY_BUDGET_CHARS);

    let system = format!("你是{character_name}。\n{identity_clean}\n\n{tpl_rendered}");

    let mut user = format!(
        "<moment>\n作者: {}\n正文: {}\n",
        post.author.name(),
        post.body.trim()
    );
    if let Some(prompt) = &post.image_prompt {
        if !prompt.trim().is_empty() {
            user.push_str(&format!("配图描述: {}\n", prompt.trim()));
        }
    }
    user.push_str("</moment>\n");

    if !comments.is_empty() {
        user.push_str("<comments>\n");
        let mut comment_lines = String::new();
        for c in comments {
            comment_lines.push_str(&format!("{}: {}\n", c.author.name(), c.body.trim()));
        }
        user.push_str(truncate_chars(&comment_lines, COMMENTS_BUDGET_CHARS));
        user.push_str("</comments>\n");
    }

    if post_is_users {
        user.push_str(&format!("\n这条动态是{user_name}发的。\n"));
    } else {
        user.push_str(&format!(
            "\n这条动态和下面的评论都在朋友圈里，{user_name}也能看到。\n"
        ));
    }
    user.push_str(&format!(
        "现在你要私下给{user_name}发一条消息，这是你们这次对话的第一句。"
    ));

    (system, user)
}
