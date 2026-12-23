; Speck game: Crumb Bum
source_filename = "speck"

@spk_game_title = unnamed_addr constant [10 x i8] c"Crumb Bum\00", align 1
@spk_game_title_len = constant i64 9
@spk_image_count = constant i32 0
@spk_images = constant [0 x {i32,i32,ptr}] []
define i32 @spk_sound_channels(i32 %handle) {
entry:
  switch i32 %handle, label %missing [
  ]
missing:
  ret i32 0
}

declare void @crumb_storage_init(ptr, i64)

define i32 @spk_sound_lookup(i32 %handle, ptr %data, ptr %sample_count) {
entry:
  store ptr null, ptr %data
  store i32 0, ptr %sample_count
  ret i32 0
}

declare void @crumb_shade(i32, i32, float, float, float, float, i32, ptr)
declare void @crumb_sample(i32, float, float, ptr)
declare void @crumb_sample_repeat(i32, float, float, ptr)
declare void @crumb_texel(i32, i32, i32, ptr)
declare void @crumb_image_size(i32, ptr)
declare i32 @crumb_load_i32(i32, i32)
declare i1 @crumb_save_i32(i32, i32)
declare void @crumb_tone(float, float, float)
declare void @crumb_noise(float, float)
declare void @crumb_sound_play(i32, float)
declare void @crumb_sound_pause()
declare void @crumb_sound_resume()
declare void @crumb_sound_stop()
declare float @crumb_sound_position()
declare void @crumb_sound_seek(float)
declare void @crumb_print_i32(i32)
declare void @crumb_debug_frame(i32, float)
declare void @crumb_clear_rgb(i32, i32, i32)
declare void @crumb_fill_rect(i32, i32, i32, i32, i32, i32, i32)
declare void @crumb_blend_rect(i32, i32, i32, i32, i32, i32, i32, i32)
declare i32 @crumb_read_rgb(i32, i32)
declare i1 @crumb_key_down(i32)
declare i1 @crumb_key_pressed(i32)
declare i1 @crumb_key_released(i32)
declare float @crumb_mouse_x()
declare float @crumb_mouse_y()
declare i1 @crumb_mouse_down(i32)
declare i1 @crumb_mouse_pressed(i32)
declare void @crumb_show_cursor(i1)
declare void @crumb_request_quit()
declare i1 @crumb_pad_down(i32)
declare i1 @crumb_pad_pressed(i32)
declare i1 @crumb_pad_released(i32)
declare i1 @crumb_pad_connected()
declare float @crumb_pad_axis(i32)
declare void @crumb_rumble(float, float, float)
declare void @crumb_play(i32, float, float, float)
declare void @crumb_channel_play(i32, i32, float, i1)
declare void @crumb_channel_stop(i32, float)
declare void @crumb_channel_volume(i32, float, float)
declare void @crumb_channel_lowpass(i32, float, float)
declare float @crumb_channel_position(i32)
declare void @crumb_master_volume(float, float)
declare float @llvm.fabs.f32(float)
declare float @llvm.floor.f32(float)
declare float @llvm.ceil.f32(float)
declare float @llvm.sin.f32(float)
declare float @llvm.cos.f32(float)
declare float @llvm.exp.f32(float)
declare float @llvm.exp2.f32(float)
declare float @llvm.log.f32(float)
declare float @llvm.sqrt.f32(float)
declare float @llvm.minnum.f32(float, float)
declare float @llvm.maxnum.f32(float, float)
declare float @llvm.pow.f32(float, float)
declare float @tanf(float)
declare float @atan2f(float, float)
declare i32 @llvm.abs.i32(i32, i1)
declare i32 @llvm.smin.i32(i32, i32)
declare i32 @llvm.smax.i32(i32, i32)
declare void @crumb_bounds_fail(i32, i32)
declare void @crumb_division_fail(i32, i32)
declare void @crumb_remainder_fail(i32, i32)

@spk_global_x = internal global float 0x4024000000000000
@spk_global_velocity = internal global float 0x409C200000000000
@spk_global_frames = internal global i32 0
@spk_global_active = internal global i1 true

define float @spk_fn_advance(float %arg0, float %arg1, float %arg2) {
entry:
  %t0 = alloca float
  store float %arg0, ptr %t0
  %t1 = alloca float
  store float %arg1, ptr %t1
  %t2 = alloca float
  store float %arg2, ptr %t2
  %t3 = load float, ptr %t0
  %t4 = load float, ptr %t1
  %t5 = load float, ptr %t2
  %t6 = fmul float %t4, %t5
  %t7 = fadd float %t3, %t6
  ret float %t7
}

define void @spk_start() {
entry:
  %t0 = alloca i32
  call void @crumb_storage_init(ptr @spk_game_title, i64 9)
  call void @crumb_print_i32(i32 1440)
  store i32 2, ptr %t0
  br label %while_condition_0
while_condition_0:
  %t1 = load i32, ptr %t0
  %t2 = icmp sgt i32 %t1, 0
  br i1 %t2, label %while_body_1, label %while_end_2
while_body_1:
  %t3 = load i32, ptr %t0
  call void @crumb_print_i32(i32 %t3)
  %t4 = load i32, ptr %t0
  %t5 = sub i32 %t4, 1
  store i32 %t5, ptr %t0
  br label %while_condition_0
while_end_2:
  ret void
}

define void @spk_update(float %arg0) {
entry:
  %t0 = alloca float
  store float %arg0, ptr %t0
  %t1 = load i1, ptr @spk_global_active
  br i1 %t1, label %if_then_0, label %if_else_2
if_then_0:
  %t2 = load float, ptr @spk_global_x
  %t3 = load float, ptr @spk_global_velocity
  %t4 = load float, ptr %t0
  %t5 = call float @spk_fn_advance(float %t2, float %t3, float %t4)
  store float %t5, ptr @spk_global_x
  br label %if_end_1
if_else_2:
  store float 0x0000000000000000, ptr @spk_global_x
  br label %if_end_1
if_end_1:
  %t6 = load i32, ptr @spk_global_frames
  %t7 = add i32 %t6, 1
  store i32 %t7, ptr @spk_global_frames
  %t8 = load float, ptr @spk_global_x
  %t9 = fcmp ogt float %t8, 0x4059000000000000
  br i1 %t9, label %if_then_3, label %if_end_4
if_then_3:
  %t10 = load float, ptr @spk_global_velocity
  %t11 = fsub float 0x0000000000000000, %t10
  store float %t11, ptr @spk_global_velocity
  br label %if_end_4
if_end_4:
  %t12 = load float, ptr @spk_global_x
  %t13 = fcmp olt float %t12, 0x0000000000000000
  br i1 %t13, label %if_then_5, label %if_end_6
if_then_5:
  %t14 = load float, ptr @spk_global_velocity
  %t15 = fsub float 0x0000000000000000, %t14
  store float %t15, ptr @spk_global_velocity
  br label %if_end_6
if_end_6:
  ret void
}

define void @spk_draw() {
entry:
  %t0 = load i32, ptr @spk_global_frames
  %t1 = load float, ptr @spk_global_x
  call void @crumb_debug_frame(i32 %t0, float %t1)
  ret void
}

@spk_uses_stereo = constant i32 0
%spk_shader = type {ptr, ptr, ptr, i32, i32, i32, ptr}
@spk_shader_count = constant i32 0
@spk_shaders = constant [0 x %spk_shader] []
@spk_metal_source = constant [1 x i8] c"\00"
