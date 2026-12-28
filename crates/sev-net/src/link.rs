//! The one thing a transport must do: carry small packets between two phones. Wi-Fi UDP, Bluetooth and the in-memory test link all
//! implement it, and everything above (ordering, resending, sessions) is shared.

/// Largest packet a session will ever hand to a link.
pub const MAX_PACKET: usize = 1100;

/// Non-blocking, unordered, may lose packets. Dropping it closes it.
pub trait Link: Send {
    /// Queue one packet. Silently dropped if the link is congested or gone.
    fn send(&mut self, packet: &[u8]);
    /// Next waiting packet, if any.
    fn recv(&mut self) -> Option<Vec<u8>>;
    fn is_open(&self) -> bool;
    /// The host has answered over this link: wherever it leads is worth remembering.
    fn confirmed(&mut self) {}
    /// Which device is at the other end, the same for every link it makes: over Wi-Fi its IP address, over
    /// Bluetooth what is known of its address there. Empty if there is no telling.
    fn device(&self) -> String {
        String::new()
    }
    /// On the host: whoever is at the other end has a seat. Its packets matter more than a stranger's.
    fn seated(&mut self) {}
}

/// Hosting side: hands over a link for every phone that knocks.
pub trait Listener: Send {
    fn accept(&mut self) -> Option<Box<dyn Link>>;
}
