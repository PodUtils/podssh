//! What a warm connection gives to those who share it: sessions, some of them
//! open before anybody asks ([`sessions`]), listeners on the far side
//! ([`listeners`]), also where its sshd forbids them ([`helper`]), and the
//! one shape in which a mux hands sessions, forwards and streams to its
//! clients ([`upstream`]).

pub mod helper;
pub mod listeners;
mod russh_open;
pub mod sessions;
pub mod upstream;
