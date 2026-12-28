//! Where "Send feedback" on the About page leads.

const PAGE: &str = "https://kuiperbelt.dev/feedback/";

/// The address of the feedback page, which then knows the app and its version. They stand behind the `#`, the part of
/// an address a browser keeps to itself: nothing is sent until the person sends it.
pub fn feedback_link(slug: &str, version: &str) -> String {
    format!("{PAGE}#{slug}-{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_and_version_stay_behind_the_hash() {
        let link = feedback_link("print-queue", "0.1.2");
        assert_eq!(
            link.split_once('#'),
            Some(("https://kuiperbelt.dev/feedback/", "print-queue-0.1.2"))
        );
    }
}
