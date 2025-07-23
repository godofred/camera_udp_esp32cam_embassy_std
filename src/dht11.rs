use esp_idf_svc::hal::delay::Delay;
use esp_idf_svc::hal::gpio::{self, Level};
use std::io::Error;
use embassy_time::{Timer};

pub struct Measurement {
    pub humidity: f32,
    pub temperature: f32,
}

pub async fn read_dht11(
    delay: &mut Delay,
    dht11: &mut gpio::PinDriver<'_, gpio::AnyIOPin, gpio::InputOutput>,
) -> Result<Measurement, Error> {
    let mut data_read = [0u8; 5];
    _ = wait_for_level(delay, &*dht11, Level::High);

    if dht11.is_high() {
        dht11.set_low().unwrap();
        Timer::after_millis(20).await;

        dht11.set_high().unwrap();
        _ = wait_for_level(delay, &*dht11, Level::Low);
        _ = wait_for_level(delay, &*dht11, Level::High);
        _ = wait_for_level(delay, &*dht11, Level::Low);
        for i in 0..40 {
            _ = wait_for_level(delay, &*dht11, Level::High);
            let time_elapsed = wait_for_level(delay, &*dht11, Level::Low);
            match time_elapsed {
                0..50 => {
                    data_read[i / 8] <<= 1;
                }
                50..=100 => {
                    data_read[i / 8] <<= 1;
                    data_read[i / 8] |= 0x1;
                }
                _ => {
                    log::error!("Could not identify bit. Length {time_elapsed} is not within expected range.");
                    continue;
                }
            }
        }
        let rh_int = data_read[0] as u16;
        let rh_dec = data_read[1] as u16;
        let checksum = data_read[4];

        let checksummed_data = data_read[0]
            .wrapping_add(data_read[1])
            .wrapping_add(data_read[2])
            .wrapping_add(data_read[3]);

        if checksummed_data != checksum {
            log::error!("Checksum failed... Discarding read!");
            return Err(Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Checksum Failed",
            ));
        }

        let rh = (rh_int * 10 + rh_dec) as f32 / 10.0;
        let mut temp = i16::from(data_read[2] & 0b0111_1111) * 10 + i16::from(data_read[3]);
        if data_read[2] & 0b1000_0000 != 0 {
            temp = -temp;
        }
        Ok(Measurement {
            humidity: rh,
            temperature: temp as f32 / 10.0,
        })
    } else {
        log::error!("DH11 line is not free, or Vcc is not plugged, or did not receive initial high signal from MCU yet... Discarding read!");
        Err(Error::new(
            std::io::ErrorKind::BrokenPipe,
            "DHT11 line is not free",
        ))
    }
}

fn wait_for_level(
    delay: &mut Delay,
    dht11: &gpio::PinDriver<'_, gpio::AnyIOPin, gpio::InputOutput>,
    level: Level,
) -> u16 {
    let mut num_tries: u16 = 0;

    while !(dht11.get_level() == level) {
        delay.delay_us(2);

        num_tries += 1;
        if num_tries > 500 {
            break;
        }
    }

    num_tries * 2
}