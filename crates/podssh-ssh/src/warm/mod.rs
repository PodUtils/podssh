//! What a warm connection gives to those who share it: sessions, some of them
//! open before anybody asks ([`sessions`]), and the one shape in which a mux
//! hands sessions, forwards and streams to its clients ([`upstream`]).

pub mod hang_up;
mod russh_open;
pub mod sessions;
pub mod upstream;
