// Программы, собранные ассемблером, выполняются на soc_top (Verilator).
// Образы пишутся в build/asm_program.hex и build/asm_data.hex: tests/rtl/soc_asm_top.v.
use marlin::verilator::{VerilatorRuntime, VerilatorRuntimeOptions};
use marlin::verilog::prelude::*;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

#[verilog(src = "tests/rtl/soc_asm_top.v", name = "soc_asm_top")]
struct SocAsmTop;

const SOC_FILES: [&str; 19] = [
    "rtl/main.v",
    "rtl/reg_we.v",
    "rtl/counter.v",
    "rtl/micro_rom.v",
    "rtl/rom.v",
    "rtl/regfile.v",
    "rtl/alu.v",
    "rtl/pc_logic.v",
    "rtl/addr_decoder.v",
    "rtl/ram.v",
    "rtl/vram.v",
    "rtl/dev_timer.v",
    "rtl/dev_capture.v",
    "rtl/dev_button.v",
    "rtl/dev_led.v",
    "rtl/dev_gate.v",
    "rtl/dev_display.v",
    "rtl/dev_ram_view.v",
    "tests/rtl/soc_asm_top.v",
];

// ROM и RAM читают файлы при первом eval(): файлы не должны меняться, пока модель не создана
static FILES_LOCK: Mutex<()> = Mutex::new(());

macro_rules! tick {
    ($m:expr) => {{
        $m.clk = 0;
        $m.eval();
        $m.clk = 1;
        $m.eval();
    }};
}

// Создаёт модель с образами из текстов hex-файлов и снимает сброс
macro_rules! start_soc {
    ($runtime:ident, $m:ident, $rom_hex:expr, $ram_hex:expr) => {
        let $runtime = {
            let files: Vec<&Path> = SOC_FILES.iter().map(|f| Path::new(*f)).collect();
            VerilatorRuntime::new(
                "build".as_ref(),
                &files,
                &[],
                [],
                VerilatorRuntimeOptions::default(),
            )?
        };
        let mut $m = {
            let _guard = FILES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            std::fs::create_dir_all("build").expect("каталог build");
            std::fs::write("build/asm_program.hex", $rom_hex).expect("образ ROM");
            std::fs::write("build/asm_data.hex", $ram_hex).expect("образ RAM");
            let mut m = $runtime.create_model_simple::<SocAsmTop>()?;
            m.clk = 0;
            m.reset = 1;
            m.btn_react = 0;
            m.remote = 0;
            m.limit = 0;
            m.ir_sensor = 0;
            m.keys = 0;
            m.frame_addr = 0;
            m.ram_view_addr = 0;
            m.eval(); // здесь ROM и RAM читают файлы
            m
        };
        tick!($m);
        tick!($m);
        $m.reset = 0;
        $m.eval();
    };
}

macro_rules! run_until_halt {
    ($m:expr, $limit:expr) => {{
        let mut ticks = 0u32;
        while $m.halt == 0 {
            assert!(ticks < $limit, "программа не остановилась за {} тактов", $limit);
            tick!($m);
            ticks += 1;
        }
        ticks
    }};
}

macro_rules! ram_word {
    ($m:expr, $addr:expr) => {{
        $m.ram_view_addr = $addr;
        $m.eval();
        $m.ram_view_data
    }};
}

#[test]
#[snafu::report]
fn duplicates_program_from_the_file_through_the_command_line() -> Result<(), VerilatorError> {
    // файл -> asm (командная строка) -> hex-файлы -> процессор
    let prefix = format!("build/asm_cli_dup_{}", std::process::id());
    let out = Command::new(env!("CARGO_BIN_EXE_asm"))
        .args(["asm/duplicates_to_zero.asm", "-o", &prefix])
        .output()
        .expect("запуск asm");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rom_hex = std::fs::read_to_string(format!("{prefix}.rom.hex")).unwrap();
    let ram_hex = std::fs::read_to_string(format!("{prefix}.ram.hex")).unwrap();
    let _ = std::fs::remove_file(format!("{prefix}.rom.hex"));
    let _ = std::fs::remove_file(format!("{prefix}.ram.hex"));

    // исходный массив берём из образа: слова данных до адреса результата (res = 16)
    let image = soc::assemble(&std::fs::read_to_string("asm/duplicates_to_zero.asm").unwrap()).unwrap();
    let array: Vec<u32> = (0..16).map_while(|a| image.ram.get(a)).collect();
    assert!(array.len() >= 2, "в программе нет массива в начале RAM");

    start_soc!(runtime, m, rom_hex, ram_hex);
    run_until_halt!(m, 10_000);

    let mut expected = Vec::new();
    for (i, &value) in array.iter().enumerate() {
        expected.push(if i > 0 && array[i - 1] == value { 0 } else { value });
    }
    for (i, &value) in array.iter().enumerate() {
        assert_eq!(ram_word!(m, i as u16), value, "массив изменился: arr[{i}]");
        assert_eq!(ram_word!(m, 16 + i as u16), expected[i], "результат res[{i}]");
    }
    assert_eq!(ram_word!(m, 16 + array.len() as u16), 0, "за результатом ничего не записано");
    Ok(())
}

#[test]
#[snafu::report]
fn subroutine_shifts_and_branches_give_the_expected_results() -> Result<(), VerilatorError> {
    let image = soc::assemble(
        "       .data
                .org 4
        res:    .word 0, 0, 0, 0
                .text
                LI    R4, res          ; база результатов
                LI    R1, 7
                JAL   R15, square      ; R2 = 49
                STORE R2, 0(R4)
                LI    R3, 1
                SHLI  R3, R3, 4        ; 16
                MOV   R5, R3
                SUBI  R5, R5, 1        ; 15
                XORI  R5, R5, 0xFF     ; 0xF0
                NOP
                STORE R5, 1(R4)
                LI    R6, -8
                SARI  R6, R6, 1        ; -4
                STORE R6, 2(R4)
                CMPI  R1, 7
                BEQ   equal
                LI    R7, 111
                JUMP  done
        equal:  LI    R7, 222
        done:   STORE R7, 3(R4)
                HALT
        square: LI    R2, 0            ; R2 = R1 * R1 сложением
                MOV   R3, R1
        again:  ADD   R2, R2, R1
                SUBI  R3, R3, 1
                BNE   again
                JR    R15",
    )
    .unwrap();

    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    run_until_halt!(m, 10_000);
    assert_eq!(ram_word!(m, 4), 49);
    assert_eq!(ram_word!(m, 5), 0xF0);
    assert_eq!(ram_word!(m, 6), 0xFFFF_FFFC);
    assert_eq!(ram_word!(m, 7), 222);
    assert_eq!(ram_word!(m, 8), 0, "за результатами ничего не записано");
    Ok(())
}

#[test]
#[snafu::report]
fn chk_line_writes_the_result_and_updates_flags() -> Result<(), VerilatorError> {
    let image = soc::assemble("
        .data
        rows:   .word 0x12FF34FF
        .text
        LOAD     R1, rows(R0)
        CHK_LINE R2, R1
        STORE    R2, 1(R0)
        CHK_LINE R2, R2
        STORE    R2, 2(R0)
        CHK_LINE R3, R2
        STORE    R3, 3(R0)
        LI       R4, 255
        CHK_LINE R0, R4
        BNE      done
        STORE    R1, 4(R0)
    done:
        HALT").unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    run_until_halt!(m, 100);
    assert_eq!(ram_word!(m, 1), 0x0012_FF34);
    assert_eq!(ram_word!(m, 2), 0x0000_1234);
    assert_eq!(ram_word!(m, 3), 0x0000_1234);
    assert_eq!(ram_word!(m, 4), 0x12FF_34FF);
    Ok(())
}

#[test]
#[snafu::report]
fn mmio_names_from_equ_drive_the_leds() -> Result<(), VerilatorError> {
    let image = soc::assemble(
        ".equ LED, -976
         .equ TIMER, -1024
                LI    R1, 0xA5
                STORE R1, LED(R0)
                LOAD  R2, TIMER(R0)
                HALT",
    )
    .unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    run_until_halt!(m, 1000);
    assert_eq!(m.led, 0xA5);
    Ok(())
}

// ---------- игра ----------

const BLOCKS: &str = include_str!("../asm/blocks.asm");

// Адреса переменных после .org 20 в blocks.asm
const X: u16 = 20;
const Y: u16 = 21;
const FORM: u16 = 22;
const GAME_OVER: u16 = 27;

macro_rules! play {
    ($m:ident, $keys:expr, $ticks:expr) => {{
        $m.keys = $keys;
        for _ in 0..$ticks {
            tick!($m);
            assert_eq!($m.halt, 0, "игра остановилась");
        }
    }};
}

macro_rules! press {
    ($m:ident, $key:expr) => {{
        play!($m, $key, 4000);
        play!($m, 0, 2000);
    }};
}

// Цвет в центре клетки. Координаты отсчитываются от нижнего левого угла поля.
macro_rules! cell {
    ($m:ident, $x:expr, $y:expr) => {{
        $m.frame_addr = (123 - 8 * $y) * 32 + 8 + 2 * $x;
        $m.eval();
        ($m.frame_data >> 24) as u8
    }};
}

#[test]
#[snafu::report]
fn blocks_move_rotate_and_fall_on_the_timer() -> Result<(), VerilatorError> {
    let image = soc::assemble(BLOCKS).unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    play!(m, 0, 25_000);
    assert_eq!(ram_word!(m, FORM), 3); // первая фигура — угол
    assert_eq!(ram_word!(m, Y), 14);
    assert_eq!(ram_word!(m, 8), 0x0818_0000); // верхнее слово маски фигуры
    assert_eq!(cell!(m, 3, 15), 0xF5);
    assert_eq!(cell!(m, 4, 15), 0x25);

    play!(m, 4, 20_000);
    assert_eq!(ram_word!(m, FORM), 4, "удержание не повторяет поворот");
    assert_eq!(cell!(m, 4, 15), 0xF5);
    assert_eq!(cell!(m, 4, 14), 0x25);
    assert_eq!(ram_word!(m, Y), 14);
    play!(m, 0, 30_000);
    assert_eq!(ram_word!(m, Y), 13, "падение на одну клетку за 50 000 тактов");
    play!(m, 1, 55_000);
    assert_eq!(ram_word!(m, X), 0, "повтор влево до стенки");
    play!(m, 2, 100_000);
    assert_eq!(ram_word!(m, X), 6, "повтор вправо до стенки");
    assert_eq!(ram_word!(m, 0), 0, "падающая фигура ещё не часть поля");
    Ok(())
}

#[test]
#[snafu::report]
fn blocks_complete_a_line_with_the_fourth_piece() -> Result<(), VerilatorError> {
    let image = soc::assemble(BLOCKS).unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    play!(m, 0, 25_000);

    // Заполняем низ поля слева направо углом, палкой, квадратом и вертикальной палкой.
    // Держим вниз до появления следующей фигуры.
    for (form, key, steps, bottom) in [(3, 1, 3, 0x03), (1, 1, 1, 0x1F), (0, 2, 2, 0x7F), (2, 2, 4, 0xE1)] {
        if form == 2 {
            press!(m, 4);
        }
        assert_eq!(ram_word!(m, FORM), form);
        for _ in 0..steps {
            press!(m, key);
        }
        for _ in 0..2000 {
            play!(m, 8, 100);
            if ram_word!(m, FORM) != form {
                break;
            }
        }
        play!(m, 0, 5000);
        assert_ne!(ram_word!(m, FORM), form);
        assert_eq!(ram_word!(m, 0) & 0xFF, bottom, "после формы {form}");
    }
    assert_eq!(ram_word!(m, 0), 0x80E1);
    assert_eq!(cell!(m, 0, 0), 0x36);
    assert_eq!(cell!(m, 1, 0), 0x25);
    assert_eq!(cell!(m, 7, 1), 0x36);
    Ok(())
}

#[test]
#[snafu::report]
fn blocks_reject_a_turn_at_the_wall_and_a_move_into_another_word() -> Result<(), VerilatorError> {
    // Вертикальная палка стоит у правого края на строках 3–5.
    // Повернуться мешает стенка, сдвинуться влево — занятая клетка на строке 4.
    let mut image = soc::assemble(&format!("
        LI R1, 7
        LI R2, 3
        LI R3, 2
        JAL R15, try_place
        LI R3, 1
        JAL R15, try_place
        LI R1, 6
        LI R3, 2
        JAL R15, try_place
        HALT
        {BLOCKS}")).unwrap();
    image.ram.set(1, 0x40);
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    run_until_halt!(m, 1000);
    assert_eq!(ram_word!(m, X), 7);
    assert_eq!(ram_word!(m, FORM), 2);
    assert_eq!(ram_word!(m, 5), 0x8000_0000);
    assert_eq!(ram_word!(m, 6), 0x8080);
    assert_eq!(ram_word!(m, 1), 0x40);
    Ok(())
}

#[test]
#[snafu::report]
fn blocks_also_run_with_four_rows() -> Result<(), VerilatorError> {
    let source = BLOCKS.replace("HEIGHT,     16", "HEIGHT,     4");
    let image = soc::assemble(&source).unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    play!(m, 0, 15_000);
    assert_eq!(ram_word!(m, Y), 2);
    assert_eq!(cell!(m, 3, 3), 0xF5);
    assert_eq!(cell!(m, 3, 4), 0);
    play!(m, 8, 30_000);
    assert_eq!(ram_word!(m, 0), 0x0818);
    assert_eq!(ram_word!(m, 1), 0);
    Ok(())
}

#[test]
#[snafu::report]
fn blocks_clear_lines_across_words() -> Result<(), VerilatorError> {
    // Вызываем подпрограмму самой прошивки. Полные строки есть с обеих сторон границы слов.
    let mut image = soc::assemble(&format!("LI R10, 4\nJAL R15, clear_lines\nHALT\n{BLOCKS}")).unwrap();
    for (i, word) in [0xFF03_0201, 0x0807_06FF, 0x0CFF_FF09, 0xFF0F_0E0D].into_iter().enumerate() {
        image.ram.set(i as u32, word);
    }
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    run_until_halt!(m, 5000);
    for (i, word) in [0x0603_0201, 0x0C09_0807, 0x000F_0E0D, 0].into_iter().enumerate() {
        assert_eq!(ram_word!(m, i as u16), word, "слово {i}");
    }
    Ok(())
}

#[test]
#[snafu::report]
fn blocks_stop_at_the_top_and_restart_on_up() -> Result<(), VerilatorError> {
    let image = soc::assemble(BLOCKS).unwrap();
    start_soc!(runtime, m, image.rom.to_hex(), image.ram.to_hex());
    play!(m, 8, 1_800_000);
    assert_eq!(ram_word!(m, GAME_OVER), 1);
    assert_ne!(ram_word!(m, 0), 0);
    assert_eq!(cell!(m, 3, 0), 0xE9);
    play!(m, 4, 30_000);
    assert_eq!(ram_word!(m, GAME_OVER), 0);
    for index in 0..4 {
        assert_eq!(ram_word!(m, index), 0);
    }
    assert_eq!(cell!(m, 3, 0), 0x25);
    assert_ne!(ram_word!(m, 8), 0);
    Ok(())
}
