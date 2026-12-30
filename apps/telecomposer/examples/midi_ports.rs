//! Lista los puertos MIDI que ve telesintesis.
fn main() {
    println!("entradas: {:?}", tele_engine::midi::input_names());
    println!("salidas:  {:?}", tele_engine::midi::output_names());
}
