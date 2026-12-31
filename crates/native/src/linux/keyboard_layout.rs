use std::time::Duration;

use anyhow::{Context, Result, bail};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
use zbus::Connection;
use zbus::connection::Builder;

use super::module::Linux;

const KDE: &str = "org.kde.keyboard";
const KDE_LAYOUTS: &str = "org.kde.KeyboardLayouts";

/// Code like `us`, variant and name to show.
type KdeLayout = (String, String, String);

impl Linux {
    pub fn activate_layout(&self, layout: &str) -> Result<()> {
        // KDE switches it back if it's changed directly
        if let Some(result) = zbus::block_on(activate_kde_layout(layout)) {
            return result;
        }
        let layouts = self.x11_layouts()?;
        let index = layouts.iter().position(|code| code == layout);
        self.lock_layout(index.with_context(|| not_found(layout, &layouts))?)
    }

    /// In the order they're switched, set by `setxkbmap` and desktops.
    fn x11_layouts(&self) -> Result<Vec<String>> {
        let property = self.atoms._XKB_RULES_NAMES;
        let reply = self.connection.get_property(false, self.root(), property, AtomEnum::STRING, 0, 1024)?.reply()?;
        Ok(parse_layouts(&String::from_utf8_lossy(&reply.value)))
    }
}

fn not_found(layout: &str, available: &[String]) -> String {
    format!("Layout '{layout}' not found. Available layouts: {}", available.join(", "))
}

/// Rules, model, layouts, variants and options, separated by 0.
fn parse_layouts(property: &str) -> Vec<String> {
    let layouts = property.split('\0').nth(2).unwrap_or_default();
    layouts.split(',').filter(|code| !code.is_empty()).map(str::to_owned).collect()
}

/// Nothing if it's another desktop.
async fn activate_kde_layout(layout: &str) -> Option<Result<()>> {
    let kde = Builder::session().method_timeout(Duration::from_secs(1)).build().await.ok()?;
    let reply = kde.call_method(Some(KDE), "/Layouts", Some(KDE_LAYOUTS), "getLayoutsList", &()).await.ok()?;
    let layouts = reply.body().deserialize::<Vec<KdeLayout>>().ok().filter(|layouts| !layouts.is_empty())?;
    Some(set_kde_layout(&kde, &layouts, layout).await)
}

async fn set_kde_layout(kde: &Connection, layouts: &[KdeLayout], layout: &str) -> Result<()> {
    let Some(index) = layouts.iter().position(|(code, ..)| code == layout) else {
        let names = layouts.iter().map(|(code, _, name)| format!("{code} ({name})")).collect::<Vec<_>>();
        bail!(not_found(layout, &names));
    };
    kde.call_method(Some(KDE), "/Layouts", Some(KDE_LAYOUTS), "setLayout", &(index as u32))
        .await
        .with_context(|| format!("Failed to switch to layout '{layout}' via KDE DBus"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_layouts_of_the_x_server() {
        assert_eq!(parse_layouts("evdev\0pc105\0us,ua\0,\0grp:alt_shift_toggle\0"), ["us", "ua"]);
        assert_eq!(parse_layouts(""), [""; 0]);
    }
}
