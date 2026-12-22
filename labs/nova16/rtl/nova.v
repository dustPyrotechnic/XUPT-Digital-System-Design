`timescale 1ns/1ps

module nova (
    input  wire        clk, tick,
    input  wire [15:0] sw,
    input  wire [4:0]  btn,
    input  wire        motion_ready,
    input  wire signed [7:0] tilt_x, tilt_y, tilt_z,
    output reg  [63:0] lights, digits,
    output reg  [23:0] rgb,
    output wire [7:0]  status, keys, rule,
    output wire [15:0] switches
);
    localparam [2:0] TIDE = 0, ORBIT = 1, LIFE = 2, RALLY = 3, TILT = 4;
    reg [2:0] mode, speed;
    reg automatic_mode, boot, evaluate, action, update, enter;
    reg intro, quiet, speed_change;
    reg home, gravity_request, active, rotate, variation;
    reg pending_up, pending_down, step_up, step_down;
    reg [2:0] next_mode;
    reg switched, sloped, vary_due, rotate_due;
    reg [4:0] scene_tick;
    reg [10:0] age;
    reg [6:0] held;
    reg [20:0] sampled, stable;
    reg [4:0] press;
    reg [15:0] pluck;
    reg [1:0] hit;
    reg [6:0] caption_time;
    reg [63:0] caption;
    reg [2:0] lean;
    reg armed;
    initial begin
        mode = TIDE;
        speed = 3;
        pending_up = 0;
        pending_down = 0;
        automatic_mode = 1;
        boot = 1;
        evaluate = 0;
        action = 0;
        update = 0;
        scene_tick = 0;
        age = 0;
        held = 0;
        sampled = 0;
        stable = 0;
        caption_time = 0;
        caption = 0;
        lean = 0;
        armed = 0;
    end

    // Resolve contact bounce per input. A switch high at boot is not a pluck.
    wire [20:0] inputs = {sw,btn};
    wire [20:0] bouncing = (inputs ^ sampled) & ~{21{boot}};
    wire [20:0] resolved = (bouncing & stable) | (~bouncing & inputs);
    always @(posedge clk) begin
        evaluate <= tick;
        action <= evaluate;
        update <= action;
        scene_tick <= update ? (5'b00001 << mode) : 5'b0;
        if (tick) begin
            sloped <= tilt_y > 8'sd20 || tilt_y < -8'sd20;
            rotate_due <= automatic_mode && age == 11'd1599;
            vary_due <= automatic_mode &&
                ((mode == ORBIT && (age == 529 || age == 1059)) ||
                 (mode == LIFE && (age == 399 || age == 799 || age == 1199)));
            sampled <= inputs;
            stable <= resolved;
            press <= boot ? 5'b0 : resolved[4:0] & ~stable[4:0];
            pluck <= boot ? 16'b0 : resolved[20:5] ^ stable[20:5];
        end
    end

    // Arm only near level. A brief bump cannot steal a scene; holding the
    // board at an angle when returning home must not instantly relaunch it.
    wire chord = stable[3] && stable[0] && (press[3] || press[0]);
    wire gesture = automatic_mode && armed && lean == 5 && sloped;
    wire request_tilt = motion_ready && (gesture || chord);
    wire manual = |press || |pluck || request_tilt;
    always @(posedge clk) begin
        if (evaluate) begin
            home <= stable[4] && held == 7'd99;
            step_up <= pending_up && !stable[0];
            step_down <= pending_down && !stable[3];
            gravity_request <= request_tilt;
            switched <= automatic_mode && |pluck;
            active <= manual;
            rotate <= rotate_due && !manual;
            next_mode <= mode == TILT || (mode == RALLY && !motion_ready) ? TIDE : mode + 3'd1;
            variation <= vary_due && !manual;
        end
    end
    wire [2:0] target = home ? TIDE : gravity_request ? TILT : press[4] || rotate ? next_mode :
                        switched ? TIDE : mode;
    wire [2:0] next_speed = home ? 3'd3 :
                            step_up && speed < 5 ? speed + 1'b1 :
                            step_down && speed > 1 ? speed - 1'b1 : speed;

    function [7:0] numeral;
        input [2:0] n;
        begin
            case (n)
                1: numeral = 8'h06;
                2: numeral = 8'h5b;
                3: numeral = 8'h4f;
                4: numeral = 8'h66;
                default: numeral = 8'h6d;
            endcase
        end
    endfunction

    // A separate dispatch cycle keeps the 100 MHz input/control path out of
    // the physics datapath. One tick still advances exactly one scene frame.
    always @(posedge clk) begin
        if (action) begin
            boot <= 0;
            enter <= boot || target != mode || home;
            // A chord is complete when the second contact settles. Do not
            // require the two switches to close within the same 10 ms frame.
            if ((target == TILT || target == TIDE) && &stable[2:1] && |press[2:1])
                hit <= 2'b11;
            else hit <= {press[1], press[2] || variation};
            if (!stable[4]) held <= 0;
            else if (held < 100) held <= held + 1'b1;
            if (home) automatic_mode <= 1;
            else if (active) automatic_mode <= 0;
            if (home || gravity_request) armed <= 0;
            else if (motion_ready && !sloped) armed <= 1;
            if (!sloped || !armed || home) lean <= 0;
            else if (lean < 5) lean <= lean + 1'b1;
            mode <= target;
            speed <= next_speed;
            if (home || rotate || active) age <= 0;
            else if (automatic_mode) age <= age + 1'b1;

            intro <= boot || home;
            quiet <= |pluck || press[1] || press[2];
            // Only a fresh press can arm a step. Overlap cancels both
            // candidates, so neither release of a chord changes speed.
            pending_up <= !home && stable[0] && !stable[3] && (pending_up || press[0]);
            pending_down <= !home && stable[3] && !stable[0] && (pending_down || press[3]);
            speed_change <= step_up || step_down;
        end
        if (update) begin
            if (quiet) caption_time <= 0;
            else if (intro) begin
                caption_time <= 7'd100;
                caption <= 64'h545c3e7740067d00; // noUA-16
            end else if (enter) begin
                caption_time <= 7'd80;
                case (mode)
                    TIDE:  caption <= 64'h3f06400078065e79; // 01 tIdE
                    ORBIT: caption <= 64'h3f5b403f507c0678; // 02 OrbIt
                    LIFE:  caption <= 64'h3f4f400038067179; // 03 LIFE
                    RALLY: caption <= 64'h3f6640507738386e; // 04 rALLy
                    default: caption <= 64'h3f6d400078063878; // 05 tILt
                endcase
            end else if (speed_change) begin
                caption_time <= 7'd55;
                caption <= {56'h6d7379795e0040, numeral(speed)};
            end else if (caption_time != 0) caption_time <= caption_time - 1'b1;
        end
    end

    wire [1:0] pattern;
    assign switches = stable[20:5];
    assign keys = {1'b0,pattern,stable[4:0]};
    assign status = {motion_ready,automatic_mode,speed,mode};
    wire [63:0] l0, l1, l2, l3, l4, d0, d1, d2, d3, d4;
    wire [23:0] c0, c1, c2, c3, c4;
    tide waves (.clk(clk), .tick(scene_tick[TIDE]), .enter(enter),
                .speed(speed), .hit(hit), .pluck(pluck), .lights(l0), .digits(d0), .rgb(c0));
    orbit orbits (.clk(clk), .tick(scene_tick[ORBIT]), .enter(enter), .pattern(pattern),
                  .speed(speed), .hit(hit), .sw(switches), .lights(l1), .digits(d1), .rgb(c1));
    cells life (.clk(clk), .tick(scene_tick[LIFE]), .enter(enter), .rule(rule),
                .speed(speed), .hit(hit), .pluck(pluck), .lights(l2), .digits(d2), .rgb(c2));
    rally court (.clk(clk), .tick(scene_tick[RALLY]), .enter(enter),
                 .speed(speed), .hit(hit), .lights(l3), .digits(d3), .rgb(c3));
    gravity inertia (.clk(clk), .tick(scene_tick[TILT]), .enter(enter),
                  .speed(speed), .hit(hit), .tilt_x(tilt_x), .tilt_y(tilt_y), .tilt_z(tilt_z),
                  .lights(l4), .digits(d4), .rgb(c4));

    // Register each engine locally before the wide mux. Otherwise LUT
    // mapping folds mode selection into each engine's last logic cone.
    reg [151:0] wave_view, orbit_view, life_view, rally_view, tilt_view;
    reg [151:0] selected;
    always @(posedge clk) begin
        wave_view <= {l0,d0,c0};
        orbit_view <= {l1,d1,c1};
        life_view <= {l2,d2,c2};
        rally_view <= {l3,d3,c3};
        tilt_view <= {l4,d4,c4};
        case (mode)
            TIDE:  selected <= wave_view;
            ORBIT: selected <= orbit_view;
            LIFE:  selected <= life_view;
            RALLY: selected <= rally_view;
            default: selected <= tilt_view;
        endcase
        {lights, digits, rgb} <= selected;
        if (caption_time != 0) digits <= caption;
    end
endmodule
