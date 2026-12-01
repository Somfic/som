export default function ({ options }) {
    const rom = options.rom ?? new Uint8Array();
    return {
        rom_len: () => rom.length,
        rom_byte: (at) => rom[at],
    };
}
