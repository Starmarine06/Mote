; Light and dark colours, owner-drawn buttons, list header text
option casemap:none
include mote.inc

EXTERN RegGetValueW:PROC
EXTERN CreateSolidBrush:PROC
EXTERN DeleteObject:PROC
EXTERN SetTextColor:PROC
EXTERN SetBkMode:PROC
EXTERN SelectObject:PROC
EXTERN FillRect:PROC
EXTERN DrawTextW:PROC
EXTERN GetWindowTextW:PROC
EXTERN SendMessageW:PROC
EXTERN InvalidateRect:PROC
EXTERN SetWindowPos:PROC
EXTERN DwmSetWindowAttribute:PROC
EXTERN SetWindowTheme:PROC
EXTERN LoadLibraryW:PROC
EXTERN GetProcAddress:PROC
EXTERN DefSubclassProc:PROC
EXTERN hMain:QWORD
EXTERN hList:QWORD
EXTERN hFont:QWORD
EXTERN curTab:DWORD

PUBLIC DetectDark
PUBLIC ApplyTheme
PUBLIC DrawButton
PUBLIC ListSubclass
PUBLIC isDark
PUBLIC clrBack
PUBLIC clrPanel
PUBLIC clrText
PUBLIC clrAccent
PUBLIC brBack
PUBLIC brPanel
PUBLIC brAccent

.data
WSTR sUxtheme, <uxtheme.dll>
WSTR sDarkExplorer, <DarkMode_Explorer>
WSTR sExplorerTheme, <Explorer>
WSTR sDarkItems, <DarkMode_ItemsView>
WSTR sItems, <ItemsView>
WSTR sPersonalize, <Software\Microsoft\Windows\CurrentVersion\Themes\Personalize>
WSTR sLightValue, <AppsUseLightTheme>

.data?
isDark      dd ?
clrBack     dd ?
clrPanel    dd ?
clrText     dd ?
clrAccent   dd ?
brBack      dq ?
brPanel     dq ?
brAccent    dq ?
pAppMode    dq ?
pFlushMenus dq ?

.code

FUNC DetectDark, 16
    mov dword ptr [rsp+LOC], 1
    mov dword ptr [rsp+LOC+4], 4
    mov rcx, -2147483647            ; HKEY_CURRENT_USER (80000001h sign-extended)
    lea rdx, sPersonalize
    lea r8, sLightValue
    mov r9d, 10h                    ; RRF_RT_REG_DWORD
    mov qword ptr [rsp+20h], 0
    lea rax, [rsp+LOC]
    mov [rsp+28h], rax
    lea rax, [rsp+LOC+4]
    mov [rsp+30h], rax
    call RegGetValueW
    xor eax, eax
    cmp dword ptr [rsp+LOC], 0
    sete al
    mov isDark, eax

    ; dark popup menus: uxtheme ordinals 135 and 136 (undocumented, optional)
    lea rcx, sUxtheme
    call LoadLibraryW
    test rax, rax
    jz dd_out
    mov rbx, rax
    mov rcx, rax
    mov edx, 135
    call GetProcAddress
    mov pAppMode, rax
    mov rcx, rbx
    mov edx, 136
    call GetProcAddress
    mov pFlushMenus, rax
dd_out:
    RETF_ 16
DetectDark ENDP

FUNC ApplyTheme, 16
    cmp isDark, 0
    je at_light
    mov clrBack, 00202020h
    mov clrPanel, 002D2D2Dh
    mov clrText, 00E8E8E8h
    mov clrAccent, 00FFB866h        ; COLORREF is 00BBGGRR
    jmp at_brushes
at_light:
    mov clrBack, 00FFFFFFh
    mov clrPanel, 00F2F2F2h
    mov clrText, 00101010h
    mov clrAccent, 00A05A00h
at_brushes:
    mov rcx, brBack
    call DeleteObject
    mov rcx, brPanel
    call DeleteObject
    mov rcx, brAccent
    call DeleteObject
    mov ecx, clrBack
    call CreateSolidBrush
    mov brBack, rax
    mov ecx, clrPanel
    call CreateSolidBrush
    mov brPanel, rax
    mov ecx, clrAccent
    call CreateSolidBrush
    mov brAccent, rax

    mov rcx, hMain
    mov edx, 20                     ; DWMWA_USE_IMMERSIVE_DARK_MODE
    lea r8, isDark
    mov r9d, 4
    call DwmSetWindowAttribute

    cmp pAppMode, 0
    je at_list
    mov ecx, 3                      ; force light
    cmp isDark, 0
    je at_mode
    mov ecx, 2                      ; force dark
at_mode:
    call pAppMode
    cmp pFlushMenus, 0
    je at_list
    call pFlushMenus
at_list:
    mov rcx, hList
    lea rdx, sExplorerTheme
    cmp isDark, 0
    je at_listTheme
    lea rdx, sDarkExplorer
at_listTheme:
    xor r8d, r8d
    call SetWindowTheme

    mov rcx, hList
    mov edx, LVM_GETHEADER
    xor r8d, r8d
    xor r9d, r9d
    call SendMessageW
    mov rcx, rax
    lea rdx, sItems
    cmp isDark, 0
    je at_headTheme
    lea rdx, sDarkItems
at_headTheme:
    xor r8d, r8d
    call SetWindowTheme

    mov rcx, hList
    mov edx, LVM_SETBKCOLOR
    xor r8d, r8d
    mov r9d, clrBack
    call SendMessageW
    mov rcx, hList
    mov edx, LVM_SETTEXTBKCOLOR
    xor r8d, r8d
    mov r9d, clrBack
    call SendMessageW
    mov rcx, hList
    mov edx, LVM_SETTEXTCOLOR
    xor r8d, r8d
    mov r9d, clrText
    call SendMessageW

    mov rcx, hMain                  ; repaint the frame
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov dword ptr [rsp+28h], 37h    ; NOSIZE|NOMOVE|NOZORDER|NOACTIVATE|FRAMECHANGED
    call SetWindowPos
    mov rcx, hMain
    xor edx, edx
    mov r8d, 1
    call InvalidateRect
    mov rcx, hList
    xor edx, edx
    mov r8d, 1
    call InvalidateRect
    RETF_ 16
ApplyTheme ENDP

; rcx = DRAWITEMSTRUCT
FUNC DrawButton, 176
    mov rsi, rcx
    mov r12d, [rsi+4]               ; control id
    mov rdi, [rsi+32]               ; hdc
    mov rax, [rsi+40]
    mov [rsp+LOC], rax              ; rect copy
    mov rax, [rsi+48]
    mov [rsp+LOC+8], rax

    xor r13d, r13d                  ; 1 = the active tab
    mov eax, curTab
    add eax, ID_TAB_PROC
    cmp eax, r12d
    sete r13b

    mov r8, brPanel
    test r13d, r13d
    jnz db_useBack
    test dword ptr [rsi+16], 1      ; ODS_SELECTED (being pressed)
    jz db_fill
db_useBack:
    mov r8, brBack
db_fill:
    mov rcx, rdi
    lea rdx, [rsp+LOC]
    call FillRect

    test r13d, r13d
    jz db_text
    mov rax, [rsp+LOC]              ; 3 px accent line under the active tab
    mov [rsp+LOC+16], rax
    mov rax, [rsp+LOC+8]
    mov [rsp+LOC+24], rax
    mov eax, [rsp+LOC+28]
    sub eax, 3
    mov [rsp+LOC+20], eax
    mov rcx, rdi
    lea rdx, [rsp+LOC+16]
    mov r8, brAccent
    call FillRect
db_text:
    mov rcx, rdi
    mov edx, 1                      ; TRANSPARENT
    call SetBkMode
    mov rcx, rdi
    mov edx, clrText
    call SetTextColor
    mov rcx, rdi
    mov rdx, hFont
    call SelectObject
    mov rcx, [rsi+24]
    lea rdx, [rsp+LOC+32]
    mov r8d, 64
    call GetWindowTextW
    mov rcx, rdi
    lea rdx, [rsp+LOC+32]
    mov r8d, -1
    lea r9, [rsp+LOC]
    mov dword ptr [rsp+20h], 25h    ; CENTER | VCENTER | SINGLELINE
    call DrawTextW
    RETF_ 176
DrawButton ENDP

; List view subclass: the header notifies the list, so text colour is set here
; rcx=hwnd, edx=msg, r8=wParam, r9=lParam
FUNC ListSubclass, 32
    mov rsi, rcx
    mov edi, edx
    mov r12, r8
    mov r13, r9
    cmp edx, WM_NOTIFY
    jne ls_default
    cmp dword ptr [r9+16], -12      ; NM_CUSTOMDRAW
    jne ls_default
    mov eax, [r9+24]                ; draw stage
    cmp eax, 1                      ; CDDS_PREPAINT
    jne ls_item
    mov eax, 20h                    ; CDRF_NOTIFYITEMDRAW
    jmp ls_out
ls_item:
    cmp eax, 10001h                 ; CDDS_ITEMPREPAINT
    jne ls_default
    mov rcx, [r9+32]
    mov edx, clrText
    call SetTextColor
    xor eax, eax                    ; CDRF_DODEFAULT
    jmp ls_out
ls_default:
    mov rcx, rsi
    mov edx, edi
    mov r8, r12
    mov r9, r13
    call DefSubclassProc
ls_out:
    RETF_ 32
ListSubclass ENDP

END
