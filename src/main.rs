use embassy_executor::Spawner;
use embassy_time::Timer;
use esp_idf_svc::hal::delay::Delay;
use esp_idf_svc::hal::gpio::{
    self, AnyIOPin, AnyInputPin, AnyOutputPin, InputPin, OutputPin, Pins,
};
use esp_idf_svc::hal::gpio::{IOPin, PinDriver};
use esp_idf_svc::hal::io::Write;
use esp_idf_svc::hal::peripherals;
use esp_idf_svc::hal::prelude::Peripherals;
use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::http::Method;
use esp_idf_svc::mdns::EspMdns;
use std::net::UdpSocket;
use std::sync::Arc;

use crate::espcam::Camera;

mod dht11;
mod espcam;
mod wifi_connection;

    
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

    let mut led_gpio = peripherals.pins.gpio2.downgrade_output();
    let led_pin = gpio::PinDriver::output(&mut led_gpio).unwrap();
    // spawner.spawn(blink_task(led_pin)).unwrap();

    let _async_wifi = wifi_connection::connect_wifi(peripherals.modem).await;

    let socket = UdpSocket::bind("0.0.0.0:4000").expect("couldn't bind to address");
    log::info!("Successfull socket binding");

    // let server_config = esp_idf_svc::http::server::Configuration::default();
    // let mut server = EspHttpServer::new(&server_config).unwrap();

    // server
    //     .fn_handler("/camera.jpg", Method::Get, move |request| {
    //         camera.get_framebuffer();
    //         // take two frames to get a fresh one
    //         let framebuffer = camera.get_framebuffer();

    //         if let Some(framebuffer) = framebuffer {
    //             let data = framebuffer.data();

    //             let headers = [
    //                 ("Content-Type", "image/jpeg"),
    //                 ("Content-Length", &data.len().to_string()),
    //             ];
    //             let mut response = request.into_response(200, Some("OK"), &headers).unwrap();
    //             response.write_all(data).unwrap();
    //         } else {
    //             let mut response = request.into_ok_response().unwrap();
    //             response.write_all("no framebuffer".as_bytes()).unwrap();
    //         }

    //         Ok::<(), esp_idf_svc::hal::io::EspIOError>(())
    //     })
    //     .unwrap();

    // let mut mdns = EspMdns::take().unwrap();
    // mdns.set_hostname("boboquinhas").unwrap();

    // // Advertise the HTTP server
    // mdns.add_service(
    //     Some("ESP HTTP Server"),
    //     "_http",
    //     "_tcp",
    //     server_config.http_port,
    //     &[],
    // )
    // .unwrap();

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

    std::mem::forget(_async_wifi);
}

#[embassy_executor::task]
async fn send_camera_frame_buffer_udp_task(
    camera_pins: CameraPins,
    socket: UdpSocket,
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
    loop {
        let framebuffer = camera.get_framebuffer();
        
        if let Some(framebuffer) = framebuffer {
            log::info!("Framebuffer size: {}", framebuffer.data().len());
            let data = framebuffer.data();
            match socket.send_to(data, "192.168.15.13:4001") {
                Ok(_) => {
                    log::info!("Sent camera data through UDP")
                }
                Err(e) => log::error!("Couldn't send camera data through UDP.\nError: {}", e),
            }
        } else {
            log::error!("no framebuffer");
        }
        Timer::after_millis(40).await;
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
