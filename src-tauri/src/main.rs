// Release-Fassung unter Windows ohne zusaetzliches Konsolenfenster.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    sportpult_lib::run()
}
