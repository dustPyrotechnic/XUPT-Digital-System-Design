// Read-only functional check for a configured XC7A100T-CSG324. SAMPLE
// captures the output cells while the FPGA retains control of every pin.
#include <ftdi.h>
#include <array>
#include <chrono>
#include <cstdio>
#include <stdexcept>
#include <thread>

using Bytes = std::array<unsigned char, 123>;

struct Cable {
    ftdi_context* usb = ftdi_new();
    bool open = false;
    ~Cable() {
        if (open) {
            // Reset the TAP, not the FPGA. No EXTEST or configuration instruction.
            const unsigned char idle[] = {0x4b, 6, 0x3f, 0x81, 0x87};
            unsigned char ack;
            ftdi_write_data(usb, idle, sizeof idle);
            ftdi_read_data(usb, &ack, 1);
            ftdi_set_bitmode(usb, 0, BITMODE_RESET);
            ftdi_usb_close(usb);
        }
        if (usb) ftdi_free(usb);
    }
    void check(int rc) {
        if (rc < 0) throw std::runtime_error(ftdi_get_error_string(usb));
    }
    void write(const unsigned char* data, int size) {
        if (ftdi_write_data(usb, data, size) != size) throw std::runtime_error("short USB write");
    }
    void read(unsigned char* data, int size) {
        const auto limit = std::chrono::steady_clock::now() + std::chrono::seconds(1);
        while (size) {
            int n = ftdi_read_data(usb, data, size);
            check(n);
            if (!n && std::chrono::steady_clock::now() > limit) throw std::runtime_error("JTAG timeout");
            size -= n;
            data += n;
        }
    }
    void connect() {
        if (!usb) throw std::runtime_error("libftdi init");
        check(ftdi_set_interface(usb, INTERFACE_A));
        ftdi_device_list* list = nullptr;
        int count = ftdi_usb_find_all(usb, &list, 0x0403, 0x6010);
        ftdi_list_free(&list);
        if (count != 1) throw std::runtime_error("expected one Digilent cable");
        check(ftdi_usb_open_desc(usb, 0x0403, 0x6010, "Digilent USB Device", nullptr));
        open = true;
        usb->usb_read_timeout = usb->usb_write_timeout = 500;
        check(ftdi_set_latency_timer(usb, 1));
        check(ftdi_set_bitmode(usb, 0, BITMODE_MPSSE));
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
        check(ftdi_tcioflush(usb));
        // Digilent channel A, 6 MHz, Test-Logic-Reset selects IDCODE.
        const unsigned char init[] = {SET_BITS_LOW,0xe8,0xeb, SET_BITS_HIGH,0,0x60, LOOPBACK_END,
            DIS_DIV_5, DIS_ADAPTIVE, DIS_3_PHASE, TCK_DIVISOR,4,0, 0x4b,6,0x3f,
            0x4b,2,1, 0x39,3,0,0,0,0,0, 0x4b,2,3, SEND_IMMEDIATE};
        write(init, sizeof init);
        unsigned char id[4];
        read(id, 4);
        if (id[0]!=0x93 || id[1]!=0x10 || id[2]!=0x63 || (id[3]&15)!=3)
            throw std::runtime_error("not an XC7A100T");
        const unsigned char sample[] = {0x4b,3,3, 0x1b,4,1, 0x4b,2,3};
        write(sample, sizeof sample);
    }
};

template<size_t N> unsigned pins(const Bytes& data, const int (&cells)[N]) {
    unsigned value = 0;
    for (size_t i=0; i<N; ++i) value |= ((data[cells[i]/8] >> (cells[i]%8)) & 1u) << i;
    return value;
}

int main() {
    try {
        Cable cable;
        cable.connect();
        // Xilinx BSDL: 989 cells, shift 984 full bits + four internal bits + Exit1.
        const int leds[] = {725,689,728,635,641,572,581,575,584,596,551,590,587,548,560,554};
        const int colors[] = {653,623,617,740,680,614};
        const int anodes[] = {695,692,539,719,632,599,214,542};
        const int cathodes[] = {536,533,683,731,605,569,659,716};
        const int buttons[] = {657,612,621,627,630};
        const int switches[] = {687,663,645,603,609,639,579,651,56,53,594,546,209,564,567,558};
        // PRELOAD ones for all unused controls; the TAP never selects EXTEST.
        std::array<unsigned char, 136> scan{0x4b,2,1, 0x39,122,0};
        for (size_t i=6; i<129; ++i) scan[i] = 0xff;
        const unsigned char tail[] = {0x1b,3,15, 0x4b,2,0x83, SEND_IMMEDIATE};
        for (size_t i=0; i<sizeof tail; ++i) scan[129+i] = tail[i];
        unsigned digits=0, green=0, rgb=0, segments=0, blanks=0, multiple=0;
        Bytes data;
        for (unsigned i=0; i<2400; i++) {
            cable.write(scan.data(), int(scan.size()));
            cable.read(data.data(), int(data.size()));
            unsigned enabled = pins(data, anodes) ^ 255;
            if (!enabled) blanks++;
            if (enabled & (enabled - 1)) multiple++;
            digits |= enabled;
            green |= pins(data, leds);
            rgb |= pins(data, colors);
            segments |= pins(data, cathodes) ^ 255;
        }
        std::printf("SAMPLE 2400: active AN=%02X CA=%02X LED=%04X RGB=%02X; blank=%u multi=%u SW=%04X BTN=%02X\n",
            digits, segments, green, rgb, blanks, multiple, pins(data, switches), pins(data, buttons));
        if (digits != 255 || multiple || !blanks || !green || !rgb || !segments)
            throw std::runtime_error("missing activity or invalid digit multiplexing");
        std::puts("PASS: FPGA drives 8 digits, blanking, green and RGB pins independently");
    } catch (const std::exception& error) {
        std::fprintf(stderr, "SAMPLE: %s\n", error.what());
        return 1;
    }
}
