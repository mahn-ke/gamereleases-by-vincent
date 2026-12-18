// release-mail.js: the "releasing tomorrow" mail (HTML only; attachments are not built)

use crate::cat;
use crate::db::MailGame;
use crate::html::*;
use crate::i18n::{A, Translator, translator};
use crate::views::cover_url;

const C_BG: &str = "#15102f";
const C_PANEL: &str = "#1d1642";
const C_PANEL2: &str = "#241b52";
const C_LINE: &str = "#2e2463";
const C_TEXT: &str = "#f1edff";
const C_MUTED: &str = "#9c90d6";
const C_ACCENT: &str = "#7c3aed";
const C_WHEN: &str = "#c4b5fd";
const C_NOIMG: &str = "#3b3170";
const C_NOIMG_TEXT: &str = "#5a4b9e";
const MAIL_FONT: &str = "system-ui,-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";
const COVER_W: &str = "120";
const COVER_H: &str = "170";
const CID_LOGO: &str = "logo@gamereleases";
const CID_PLAT: &str = "platforms@gamereleases";
const CID_NO_COVER: &str = "no-cover@gamereleases";

fn icon_line(cid: &str, text: &str, color: &str, top: &str) -> String {
    cat!(r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="border-collapse:collapse;margin-top:"#, top, r#"px;">
        <tr>
            <td width="16" valign="top" style="width:16px;padding:1px 6px 0 0;line-height:0;"><img src="cid:"#, cid, r#"" width="16" height="16" alt="" style="display:block;width:16px;height:16px;border:0;"></td>
            <td valign="top" style="font-family:"#, MAIL_FONT, r#";font-size:13px;line-height:18px;color:"#, color, r#";">"#, esc(text), r#"</td>
        </tr>
    </table>"#)
}

fn mail_cover(g: &MailGame, t: &Translator) -> String {
    let url = cover_url(&g.cover, "t_cover_big");
    let image = if !url.is_empty() {
        cat!(r#"<img src=""#, esc(&url), r#"" width=""#, COVER_W, r#"" height=""#, COVER_H, r#"" alt=""#, esc(&t.t("cover", &[A::S(&g.name)])), r#"" style="display:block;width:"#, COVER_W, r#"px;height:"#, COVER_H, r#"px;border:0;border-radius:8px;object-fit:cover;background-color:"#, C_PANEL2, r#";color:"#, C_MUTED, r#";font-family:"#, MAIL_FONT, r#";font-size:12px;">"#)
    } else {
        cat!(r#"<table class="noimg" role="presentation" width=""#, COVER_W, r#"" cellpadding="0" cellspacing="0" border="0" bgcolor=""#, C_NOIMG, r#"" style="width:"#, COVER_W, r#"px;border-collapse:separate;background-color:"#, C_NOIMG, r#";border-radius:8px;">
            <tr><td height=""#, COVER_H, r#"" align="center" valign="middle" style="height:"#, COVER_H, r#"px;font-family:"#, MAIL_FONT, r#";font-size:13px;color:"#, C_NOIMG_TEXT, r#";">
                <img src="cid:"#, CID_NO_COVER, r#"" width="48" height="48" alt="" style="display:block;margin:0 auto 6px;width:48px;height:48px;border:0;">"#, esc(&t.s("noImage")), r#"
            </td></tr>
        </table>"#)
    };
    if g.url.is_empty() {
        return image;
    }
    cat!(r#"<a href=""#, esc(&g.url), r#"" target="_blank" style="display:block;text-decoration:none;">"#, image, "</a>")
}

fn mail_game_card(g: &MailGame, t: &Translator) -> String {
    let title = if g.url.is_empty() {
        esc(&g.name)
    } else {
        cat!(r#"<a href=""#, esc(&g.url), r#"" target="_blank" style="color:"#, C_TEXT, r#";text-decoration:none;">"#, esc(&g.name), "</a>")
    };
    let mut platforms = g.platforms.join(" / ");
    if platforms.is_empty() {
        platforms = t.s("platformsTba");
    }
    cat!(r#"<tr><td style="padding:0 0 12px;">
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor=""#, C_PANEL, r#"" style="width:100%;border-collapse:separate;background-color:"#, C_PANEL, r#";border:1px solid "#, C_LINE, r#";border-radius:10px;">
            <tr>
                <td class="cover" width=""#, COVER_W, r#"" valign="top" style="width:"#, COVER_W, r#"px;padding:12px;">"#, mail_cover(g, t), r#"</td>
                <td valign="top" style="padding:14px 14px 12px 4px;">
                    <h2 style="margin:0;font-family:"#, MAIL_FONT, r#";font-size:17px;line-height:22px;font-weight:600;color:"#, C_TEXT, r#";">"#, title, r#"</h2>
                    "#, icon_line(CID_PLAT, &platforms, C_MUTED, "6"), r#"
                </td>
            </tr>
        </table>
    </td></tr>"#)
}

fn mail_button(href: &str, label: &str) -> String {
    let (href, label) = (esc(href), esc(label));
    cat!(r#"<!--[if mso]>
        <v:roundrect xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w="urn:schemas-microsoft-com:office:word" href=""#, href, r#"" style="height:42px;v-text-anchor:middle;width:240px;" arcsize="19%" stroke="f" fillcolor=""#, C_ACCENT, r#"">
            <w:anchorlock/>
            <center style="color:#ffffff;font-family:'Segoe UI',Arial,sans-serif;font-size:15px;font-weight:bold;">"#, label, r#"</center>
        </v:roundrect>
        <![endif]--><!--[if !mso]><!-- --><a href=""#, href, r#"" target="_blank" style="display:inline-block;background-color:"#, C_ACCENT, r#";color:#ffffff;font-family:"#, MAIL_FONT, r#";font-size:15px;font-weight:600;line-height:42px;width:240px;text-align:center;text-decoration:none;border-radius:8px;-webkit-text-size-adjust:none;">"#, label, r#"</a><!--<![endif]-->"#)
}

pub fn host_of(base_url: &str) -> &str {
    let rest = &base_url[base_url.find("://").map(|i| i + 3).unwrap_or(0)..];
    match rest.find(['/', '?', '#']) {
        Some(i) => &rest[..i],
        None => rest,
    }
}

pub fn render_release_mail(games: &[MailGame], day: &str, base_url: &str, unsubscribe_url: &str, locale: &str) -> String {
    let t = translator(locale);
    let date = t.long_date(day);
    let headline = t.s(if games.len() == 1 { "mailUpcomingOne" } else { "mailUpcomingMany" });
    let preheader = if games.len() == 1 {
        t.t("mailPreheaderOne", &[A::S(&games[0].name), A::S(&date)])
    } else {
        t.t("mailPreheaderMany", &[A::I(games.len() as i64), A::S(&date)])
    };
    let site = cat!(r#"<a href=""#, esc(base_url), r#"" target="_blank" style="color:"#, C_WHEN, r#";text-decoration:underline;">"#, esc(host_of(base_url)), "</a>");
    let why_text = t.s("mailWhy");
    let why: Vec<&str> = why_text.split("{site}").collect();
    let why_after = why.get(1).copied().unwrap_or("");
    let reminders_url = cat!(base_url, "/reminders");
    let unsubscribe = if unsubscribe_url.is_empty() {
        String::new()
    } else {
        cat!(r#"<br><br><a href=""#, esc(unsubscribe_url), r#"" target="_blank" style="color:"#, C_WHEN, r#";text-decoration:underline;">"#, esc(&t.s("unsubscribe")), "</a>")
    };
    let cards = join(games, |g| mail_game_card(g, &t));
    let preheader_pad = "&#847;&zwnj;&nbsp;".repeat(60);
    cat!(r#"<!DOCTYPE html>
<html lang=""#, t.locale, r#"" xmlns="http://www.w3.org/1999/xhtml" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="X-UA-Compatible" content="IE=edge">
<meta name="x-apple-disable-message-reformatting">
<meta name="format-detection" content="telephone=no, date=no, address=no, email=no">
<meta name="color-scheme" content="dark">
<meta name="supported-color-schemes" content="dark">
<title>"#, esc(&headline), r#"</title>
<!--[if mso]><noscript><xml><o:OfficeDocumentSettings><o:PixelsPerInch>96</o:PixelsPerInch></o:OfficeDocumentSettings></xml></noscript>
<style>body, table, td, h1, h2, p, a { font-family: 'Segoe UI', Arial, sans-serif !important; }</style><![endif]-->
<style>
:root { color-scheme: dark; supported-color-schemes: dark; }
body { margin: 0; padding: 0; width: 100%; background-color: "#, C_BG, r#"; }
@media (max-width: 480px) {
    .cover { width: 96px !important; padding: 10px !important; }
    .cover a > img, .cover > img { width: 96px !important; height: 136px !important; }
    .noimg { width: 96px !important; }
    .noimg td { height: 136px !important; }
}
</style>
</head>
<body bgcolor=""#, C_BG, r#"" style="margin:0;padding:0;width:100%;background-color:"#, C_BG, r#";color:"#, C_TEXT, r#";-webkit-text-size-adjust:100%;-ms-text-size-adjust:100%;">
<div style="display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;color:"#, C_BG, r#";">"#, esc(&preheader), preheader_pad, r#"</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor=""#, C_BG, r#"" style="width:100%;border-collapse:collapse;background-color:"#, C_BG, r#";">
    <tr><td align="center" style="padding:28px 12px 32px;">
        <!--[if mso]><table role="presentation" width="560" align="center" cellpadding="0" cellspacing="0" border="0"><tr><td><![endif]-->
        <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:560px;border-collapse:collapse;">
            <tr><td style="padding:0 0 4px;">
                <table role="presentation" cellpadding="0" cellspacing="0" border="0" style="border-collapse:collapse;">
                    <tr>
                        <td width="32" valign="middle" style="width:32px;padding:0 10px 0 0;line-height:0;"><img src="cid:"#, CID_LOGO, r#"" width="32" height="32" alt="gamereleases" style="display:block;width:32px;height:32px;border:0;border-radius:7px;"></td>
                        <td valign="middle"><h1 style="margin:0;font-family:"#, MAIL_FONT, r#";font-size:24px;line-height:32px;font-weight:700;letter-spacing:-0.02em;color:"#, C_TEXT, r#";">"#, esc(&headline), r#"</h1></td>
                    </tr>
                </table>
            </td></tr>
            <tr><td style="padding:0 0 18px;font-family:"#, MAIL_FONT, r#";font-size:15px;line-height:21px;color:"#, C_MUTED, r#";">"#, esc(&t.s("mailReleasingTomorrow")), r#" <strong style="color:"#, C_TEXT, r#";">"#, esc(&date), r#"</strong></td></tr>
            "#, cards, r#"
            <tr><td align="center" style="padding:12px 0 24px;">"#, mail_button(&reminders_url, &t.s("mailManage")), r#"</td></tr>
            <tr><td align="center" style="border-top:1px solid "#, C_LINE, r#";padding:16px 8px 0;font-family:"#, MAIL_FONT, r#";font-size:12px;line-height:18px;color:"#, C_MUTED, r#";">
                "#, esc(why[0]), site, esc(why_after), r#"
                "#, unsubscribe, r#"
            </td></tr>
        </table>
        <!--[if mso]></td></tr></table><![endif]-->
    </td></tr>
</table>
</body>
</html>"#)
}
