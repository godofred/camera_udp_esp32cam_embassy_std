use embassy_sync::blocking_mutex::raw::ThreadModeRawMutex;
use core::cell::RefCell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_executor::Spawner;
use embassy_time::Timer;
use esp_idf_svc::hal::delay::Delay;
use esp_idf_svc::hal::gpio::{
    self, AnyIOPin, IOPin, OutputPin
};
use esp_idf_svc::hal::gpio::{PinDriver};
use esp_idf_svc::hal::peripherals;
use std::net::UdpSocket;

use crate::espcam::Camera;

mod dht11;
mod espcam;
mod wifi_connection;

static IS_DHT11_RUNNING: Mutex<ThreadModeRawMutex, RefCell<bool>> = Mutex::new(RefCell::new(false));


struct CameraPins {
    gpio32: gpio::Gpio32,
    gpio0: gpio::Gpio0,
    gpio5: gpio::Gpio5,
    gpio18: gpio::Gpio18,
    gpio19: gpio::Gpio19,
    gpio21: gpio::Gpio21,
    gpio36: gpio::Gpio36,
    gpio39: gpio::Gpio39,
    gpio34: gpio::Gpio34,
    gpio35: gpio::Gpio35,
    gpio25: gpio::Gpio25,
    gpio23: gpio::Gpio23,
    gpio22: gpio::Gpio22,
    gpio26: gpio::Gpio26,
    gpio27: gpio::Gpio27,
}

fn init() {
    let link_patches = esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    init();

    let peripherals = peripherals::Peripherals::take().unwrap();

    log::info!("Hello, world!");

    let led_gpio = peripherals.pins.gpio4.downgrade_output();
    let led_pin = gpio::PinDriver::output(led_gpio).unwrap();
    // spawner.spawn(blink_task(led_pin)).unwrap();

    let _wifi = wifi_connection::async_connect_wifi(peripherals.modem).await;

    let socket = UdpSocket::bind("0.0.0.0:4000").expect("couldn't bind to address");
    log::info!("Successfull socket binding");
    let socket: &'static UdpSocket = Box::leak(Box::new(socket));

    let camera_pins = CameraPins {
        gpio32: peripherals.pins.gpio32,
        gpio0: peripherals.pins.gpio0,
        gpio5: peripherals.pins.gpio5,
        gpio18: peripherals.pins.gpio18,
        gpio19: peripherals.pins.gpio19,
        gpio21: peripherals.pins.gpio21,
        gpio36: peripherals.pins.gpio36,
        gpio39: peripherals.pins.gpio39,
        gpio34: peripherals.pins.gpio34,
        gpio35: peripherals.pins.gpio35,
        gpio25: peripherals.pins.gpio25,
        gpio23: peripherals.pins.gpio23,
        gpio22: peripherals.pins.gpio22,
        gpio26: peripherals.pins.gpio26,
        gpio27: peripherals.pins.gpio27,
    };

    spawner
        .spawn(send_camera_frame_buffer_udp_task(
            camera_pins,
            socket,
        ))
        .unwrap();

    let dht11_pin = peripherals.pins.gpio15.downgrade();
    spawner
        .spawn(send_dht11_udp_task(dht11_pin, socket))
        .unwrap();

    std::mem::forget(_wifi);
}

#[embassy_executor::task]
async fn send_camera_frame_buffer_udp_task(
    camera_pins: CameraPins,
    socket: &'static UdpSocket,
) {
    let camera = Camera::new(
        camera_pins.gpio32,
        camera_pins.gpio0,
        camera_pins.gpio5,
        camera_pins.gpio18,
        camera_pins.gpio19,
        camera_pins.gpio21,
        camera_pins.gpio36,
        camera_pins.gpio39,
        camera_pins.gpio34,
        camera_pins.gpio35,
        camera_pins.gpio25,
        camera_pins.gpio23,
        camera_pins.gpio22,
        camera_pins.gpio26,
        camera_pins.gpio27,
        esp_idf_sys::camera::pixformat_t_PIXFORMAT_JPEG,
        esp_idf_sys::camera::framesize_t_FRAMESIZE_XGA,
    )
    .unwrap();

    camera.get_framebuffer(); // Throw away the first call to get a fresh framebuffer
    let mut execute: bool;
    loop {
        Timer::after_millis(40).await;
        execute = true;
        IS_DHT11_RUNNING.lock(|f| {
            let dht11_is_running = f.borrow_mut();
            if *dht11_is_running{
                execute = false;
            }
        });
        if !execute { continue; }

        let framebuffer = camera.get_framebuffer();
        
        if let Some(framebuffer) = framebuffer {
            log::debug!("Framebuffer size: {}", framebuffer.data().len());
            let data = framebuffer.data();
            let data_type: u8 = 1;
            let mut packet = Vec::with_capacity(1 + data.len());
            packet.push(data_type);
            packet.extend_from_slice(data);
            match socket.send_to(&packet, "231.2.3.1:4001") {
                Ok(_) => {
                    log::debug!("Sent camera data through UDP")
                }
                Err(e) => log::error!("Couldn't send camera data through UDP.\nError: {}", e),
            }
        } else {
            log::error!("no framebuffer");
        }
    }
}


#[embassy_executor::task]
async fn send_dht11_udp_task(dht11_pin: AnyIOPin, socket: &'static UdpSocket) {
    let mut delay = Delay::new_default();

    let mut dht11 = gpio::PinDriver::input_output_od(dht11_pin).unwrap();
    dht11.set_high().unwrap();

    loop {
        IS_DHT11_RUNNING.lock(|f| {
            f.replace(true);
        });

        match dht11::read_dht11(&mut delay, &mut dht11).await {
            Ok(measurement) => {
                let measurement_string = format!(
                    "Temp: {}°C - RH: {}%",
                    measurement.temperature, measurement.humidity,
                );
                log::info!("{}", measurement_string);
                
                let data_bytes = measurement_string.as_bytes();
                let data_type: u8 = 0;
                let mut packet = Vec::with_capacity(1 + data_bytes.len());
                packet.push(data_type);
                packet.extend_from_slice(data_bytes);

                match socket.send_to(&packet, "231.2.3.1:4001") {
                    Ok(_) => {
                        log::debug!("Sent DHT11 data through UDP")
                    },
                    Err(_) => log::error!("Couldn't send DHT11 data through UDP"),
                }
            }
            Err(error) => log::error!("Invalid DHT11 read\n{error:?}"),
        }
        IS_DHT11_RUNNING.lock(|f| {
            f.replace(false);
        });
        Timer::after_millis(1000).await;
    }
}

#[embassy_executor::task(pool_size = 2)]
async fn blink_task(mut pin: PinDriver<'static, gpio::AnyOutputPin, gpio::Output>) {
    loop {
        pin.set_high().unwrap();
        Timer::after_millis(500).await;
        pin.set_low().unwrap();
        Timer::after_millis(500).await;
    }
}
