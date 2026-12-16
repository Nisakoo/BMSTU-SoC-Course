; Поле 8 клеток в ширину. Начало координат в левом нижнем углу.
.equ    HEIGHT,     16      ; Высота в строках: 4, 8, 12 или 16
.equ    TIMER,      -1024
.equ    KEYS,       -989    ; Биты 0–3: влево, вправо, вверх, вниз

; При 100 000 тактов/с таймер прибавляет 2000 за секунду
.equ    FALL,       1000    ; Падение каждые 0,5 с
.equ    FAST_FALL,  160     ; Вниз: 80 мс
.equ    REPEAT,     300     ; Повтор влево и вправо: 150 мс

        .data
; Четыре строки в слове, младший байт внизу, младший бит слева.
; Пятое слово всегда пустое: фигура может попасть сразу в два слова.
field:      .word 0, 0, 0, 0, 0
piece:      .word 0, 0, 0, 0, 0
old_field:  .word 0, 0, 0, 0
old_piece:  .word 0, 0, 0, 0

        .org 20
pos_x:      .word 0
pos_y:      .word 0
form:       .word 0
held:       .word 0
last_fall:  .word 0
last_move:  .word 0
seed:       .word 0x3521
game_over:  .word 0

; Номер формы: 0 — квадрат, 1–2 — палка, 3–6 — угол.
; По одному байту на строку. Например, 0x0103 — две клетки внизу и одна над левой.
masks:      .word 0x0303, 0x07, 0x010101, 0x0103, 0x0301, 0x0302, 0x0203
heights:    .word 2, 1, 3, 2, 2, 2, 2
max_x:      .word 6, 5, 7, 6, 6, 6, 6
turn:       .word 0, 2, 1, 4, 5, 6, 3

; Клетка 8×8. По два слова RGB332 на верх, середину и низ.
; Правый столбец и нижнюю строку оставляем чёрными для промежутка.
empty:      .word 0x25252500, 0x00002525, 0x25252525, 0x00252525, 0x25252500, 0x00002525
fixed:      .word 0x7F7F7F00, 0x00007F7F, 0x36363636, 0x00363636, 0x2E2E2E00, 0x00002E2E
active:     .word 0xFEFEFE00, 0x0000FEFE, 0xF5F5F5F5, 0x00F5F5F5, 0xEDEDED00, 0x0000EDED
lost:       .word 0xF2F2F200, 0x0000F2F2, 0xE9E9E9E9, 0x00E9E9E9, 0xC5C5C500, 0x0000C5C5

        .text
; R10 хранит число слов поля всю игру. R15 — адрес возврата из подпрограммы.
    LI R10, HEIGHT
    SHRI R10, R10, 2

new_game:
    STORE R0, game_over(R0)
    MOV R1, R0
    LI R2, -1
clear_field:
    STORE R0, field(R1)
    STORE R0, piece(R1)
    ; При первом выводе нужно нарисовать даже пустые клетки
    STORE R2, old_field(R1)
    STORE R2, old_piece(R1)
    ADDI R1, R1, 1
    CMP R1, R10
    BLTU clear_field

spawn:
    ; xorshift32. Берём два младших бита, пропускаем 2.
    LOAD R4, seed(R0)
random:
    SHLI R5, R4, 13
    XOR R4, R4, R5
    SHRI R5, R4, 17
    XOR R4, R4, R5
    SHLI R5, R4, 5
    XOR R4, R4, R5
    ANDI R3, R4, 3
    CMPI R3, 2
    BEQ random
    STORE R4, seed(R0)

    LI R1, 3
    LI R2, HEIGHT
    SUBI R2, R2, 1
    JAL R15, try_place
    BNE finish
    JAL R15, draw
    LOAD R1, TIMER(R0)
    STORE R1, last_fall(R0)
    STORE R1, last_move(R0)
    LOAD R1, KEYS(R0)
    STORE R1, held(R0)

loop:
    ; R11 — зажатые кнопки, R12 — новые нажатия, R13 — время.
    ; R14 выставляет try_place, если нужно перерисовать поле.
    LOAD R11, KEYS(R0)
    LOAD R1, held(R0)
    XOR R12, R11, R1
    AND R12, R12, R11
    STORE R11, held(R0)
    LOAD R13, TIMER(R0)
    MOV R14, R0

    ANDI R1, R12, 4
    BEQ horizontal
    LOAD R1, pos_x(R0)
    LOAD R2, pos_y(R0)
    LOAD R3, form(R0)
    LOAD R3, turn(R3)
    JAL R15, try_place

horizontal:
    ANDI R4, R11, 3
    BEQ gravity
    CMPI R4, 3          ; Нажаты обе стрелки
    BEQ gravity
    ANDI R5, R12, 3
    BNE move
    LOAD R5, last_move(R0)
    SUB R5, R13, R5
    CMPI R5, REPEAT
    BLTU gravity

move:
    STORE R13, last_move(R0)
    LOAD R1, pos_x(R0)
    LOAD R2, pos_y(R0)
    LOAD R3, form(R0)
    CMPI R4, 1
    BEQ left
    ADDI R1, R1, 1
    JUMP move_side
left:
    SUBI R1, R1, 1
move_side:
    JAL R15, try_place

gravity:
    LOAD R5, last_fall(R0)
    SUB R5, R13, R5     ; Разность работает и при переполнении таймера
    LI R4, FALL
    ANDI R1, R11, 8
    BEQ check_time
    ANDI R1, R12, 8
    BNE drop            ; Первое нажатие вниз срабатывает сразу
    LI R4, FAST_FALL
check_time:
    CMP R5, R4
    BLTU render

drop:
    STORE R13, last_fall(R0)
    LOAD R1, pos_x(R0)
    LOAD R2, pos_y(R0)
    SUBI R2, R2, 1
    LOAD R3, form(R0)
    JAL R15, try_place
    BNE lock_piece

render:
    CMPI R14, 0
    BEQ loop
    JAL R15, draw
    JUMP loop

lock_piece:
    MOV R1, R0
merge:
    LOAD R2, field(R1)
    LOAD R3, piece(R1)
    OR R2, R2, R3
    STORE R2, field(R1)
    STORE R0, piece(R1)
    ADDI R1, R1, 1
    CMP R1, R10
    BLTU merge
    JAL R15, clear_lines
    JUMP spawn

finish:
    ; Новая фигура не поместилась. Подсвечиваем собранные клетки красным.
    LI R1, 1
    STORE R1, game_over(R0)
    JAL R15, draw
wait_release:
    LOAD R1, KEYS(R0)
    ANDI R1, R1, 4
    BNE wait_release
wait_up:
    LOAD R1, KEYS(R0)
    ANDI R1, R1, 4
    BEQ wait_up
    JUMP new_game

; R1, R2 — координаты левого нижнего угла, R3 — номер формы.
; При успехе сохраняем новое положение и возвращаем Z = 1.
; Если ход невозможен, состояние фигуры не меняется. R10–R13 сохраняются.
try_place:
    LOAD R4, max_x(R3)
    CMP R4, R1          ; При сдвиге за левый край x = -1, без знака это больше max_x
    BLTU blocked
    CMPI R2, HEIGHT     ; При падении за нижний край y = -1
    BGEU blocked
    LI R4, HEIGHT
    LOAD R5, heights(R3)
    SUB R4, R4, R5
    CMP R4, R2
    BGEU make_mask
    MOV R2, R4          ; При появлении и повороте у верхнего края

make_mask:
    LOAD R5, masks(R3)
    SHL R5, R5, R1
    SHRI R7, R2, 2      ; Номер слова
    LI R6, 0
    ANDI R4, R2, 3
    SHLI R4, R4, 3      ; Смещение строки в слове, в битах
    BEQ collision       ; Сдвиг на 32 в АЛУ дал бы сдвиг на 0
    LI R8, 32
    SUB R8, R8, R4
    SHR R6, R5, R8      ; Часть фигуры в следующем слове
    SHL R5, R5, R4

collision:
    LOAD R8, field(R7)
    AND R8, R8, R5
    BNE blocked
    ADDI R9, R7, 1
    LOAD R8, field(R9)
    AND R8, R8, R6
    BNE blocked

    STORE R1, pos_x(R0)
    STORE R2, pos_y(R0)
    STORE R3, form(R0)
    LI R8, piece
    STORE R0, 0(R8)
    STORE R0, 1(R8)
    STORE R0, 2(R8)
    STORE R0, 3(R8)
    STORE R5, piece(R7)
    STORE R6, piece(R9)
    LI R14, 1
    CMPI R0, 0
    JR R15

blocked:
    LI R4, 1            ; Z = 0
    JR R15

; Идём от нижнего слова поля к верхнему.
clear_lines:
    MOV R1, R0
check_word:
    LOAD R2, field(R1)
    CHK_LINE R3, R2
    CMP R2, R3
    BEQ next_word

    ; Верхний байт R3 освободился. Опускаем по строке из слов выше.
    MOV R4, R1
carry:
    ADDI R5, R4, 1
    CMP R5, R10
    BGEU last_word
    LOAD R6, field(R5)
    SHLI R7, R6, 24
    OR R3, R3, R7
    STORE R3, field(R4)
    SHRI R3, R6, 8
    MOV R4, R5
    JUMP carry
last_word:
    STORE R3, field(R4)
    JUMP check_word     ; В это же слово могла попасть ещё одна полная строка
next_word:
    ADDI R1, R1, 1
    CMP R1, R10
    BLTU check_word
    JR R15

; Сравниваем с предыдущим кадром отдельно поле и падающую фигуру.
; R1 — номер слова, R2 и R3 — маски клеток, R4 — что изменилось.
draw:
    MOV R1, R0
    LI R11, fixed
    LOAD R12, game_over(R0)
    CMPI R12, 0
    BEQ draw_word
    LI R11, lost

draw_word:
    LOAD R2, field(R1)
    LOAD R3, piece(R1)
    LOAD R4, old_field(R1)
    LOAD R5, old_piece(R1)
    STORE R2, old_field(R1)
    STORE R3, old_piece(R1)
    XOR R4, R4, R2
    XOR R5, R5, R3
    OR R4, R4, R5
    CMPI R12, 0
    BEQ check_changes
    OR R4, R4, R2       ; При проигрыше меняется цвет всех занятых клеток

check_changes:
    CMPI R4, 0
    BEQ next_draw_word
    ; Слева от поля 32 пикселя. Нижняя клетка начинается на строке 120.
    ; В строке экрана 32 слова, в четырёх рядах клеток — 1024 слова.
    SHLI R5, R1, 10
    LI R6, 0x1F08
    SUB R5, R6, R5
    MOV R6, R0

draw_cell:
    ANDI R7, R4, 1
    BEQ next_cell
    LI R7, active
    ANDI R8, R3, 1
    BNE paint
    MOV R7, R11
    ANDI R8, R2, 1
    BNE paint
    LI R7, empty

paint:
    LOAD R8, 0(R7)
    LOAD R9, 1(R7)
    STORE R8, 0(R5)
    STORE R9, 1(R5)
    LOAD R8, 2(R7)
    LOAD R9, 3(R7)
    STORE R8, 32(R5)
    STORE R9, 33(R5)
    STORE R8, 64(R5)
    STORE R9, 65(R5)
    STORE R8, 96(R5)
    STORE R9, 97(R5)
    STORE R8, 128(R5)
    STORE R9, 129(R5)
    STORE R8, 160(R5)
    STORE R9, 161(R5)
    LOAD R8, 4(R7)
    LOAD R9, 5(R7)
    STORE R8, 192(R5)
    STORE R9, 193(R5)

next_cell:
    SHRI R2, R2, 1
    SHRI R3, R3, 1
    SHRI R4, R4, 1
    BEQ next_draw_word
    ADDI R5, R5, 2
    ADDI R6, R6, 1
    ANDI R7, R6, 7
    BNE draw_cell
    SUBI R5, R5, 272    ; 16 слов к началу ряда и 8 строк экрана вверх
    JUMP draw_cell
next_draw_word:
    ADDI R1, R1, 1
    CMP R1, R10
    BLTU draw_word
    JR R15
