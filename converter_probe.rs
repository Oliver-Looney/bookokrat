#[cfg(test)]
mod perf_probe {
    use super::*;

    fn cache(count: usize) -> ConverterEngine {
        let mut picker = Picker::from_fontsize((8, 16));
        picker.set_protocol_type(ProtocolType::Iterm2);
        let mut engine = ConverterEngine::new(picker, 2, false, false);
        engine.page_cache.resize_with(count, || None);
        for page in 0..count.min(10) {
            let data = Arc::new(PageData {
                img_data: crate::pdf::ImageData {
                    pixels: vec![255; 320 * 160 * 3],
                    width_px: 320,
                    height_px: 160,
                    width_cell: 40,
                    height_cell: 10,
                    channels: 3,
                },
                page_num: page,
                scale_factor: 1.,
                requested_scale: 1.,
                achieved_scale: 1.,
                render_area_width_cells: 40,
                render_area_height_cells: 10,
                line_bounds: vec![],
                link_rects: vec![],
                page_height_px: 160.,
            });
            engine.update_cache_for_page(page, &data);
            engine.last_viewport_by_page.insert(
                page,
                ViewportUpdate {
                    page,
                    y_offset_cells: 0,
                    x_offset_cells: 0,
                    viewport_height_cells: 10,
                    viewport_width_cells: 40,
                },
            );
        }
        engine
    }

    #[test]
    fn edit_comment() {
        let (tx, rx) = flume::unbounded();
        for n in [0, 10, 500] {
            let mut engine = cache(n.max(1));
            let mut rects: Vec<_> = (0..n)
                .map(|page| SelectionRect {
                    page,
                    topleft_x: 2,
                    topleft_y: 2,
                    bottomright_x: 30,
                    bottomright_y: 10,
                })
                .collect();
            for action in ["load", "repeat", "edit", "delete"] {
                if action == "edit" {
                    if n == 0 {
                        continue;
                    }
                    rects[0].bottomright_x += 1;
                } else if action == "delete" {
                    if n == 0 {
                        continue;
                    }
                    rects.remove(0);
                }
                engine
                    .handle_msg(ConversionCommand::UpdateComments(rects.clone()), &tx)
                    .unwrap();
                let mut bytes = 0;
                let mut pages = Vec::new();
                for frame in rx.try_iter() {
                    let frame = frame.unwrap();
                    pages.push(frame.index);
                    let ConvertedImage::Tiled { tiles, .. } = frame.image else {
                        panic!()
                    };
                    for tile in tiles {
                        let Protocol::ITerm2(ref image) = *tile.protocol else {
                            panic!()
                        };
                        bytes += image.data.len();
                    }
                }
                println!("{n} {action} frames={} payload={bytes}", pages.len());
            }
        }
    }

    #[test]
    fn replace_page() {
        let mut engine = cache(1);
        let (tx, rx) = flume::unbounded();
        engine
            .rerender_page(0, &OverlaySet::default(), &tx)
            .unwrap();
        rx.recv().unwrap().unwrap();
        let page = engine.page_cache[0].as_ref().unwrap();
        let data = page.data.clone();
        let tiles = page.tile_cache.len();
        let mut times = vec![];
        for _ in 0..32 {
            let t = std::time::Instant::now();
            for _ in 0..10000 {
                engine.update_cache_for_page(0, std::hint::black_box(&data));
            }
            times.push(t.elapsed().as_micros());
        }
        times.remove(0);
        times.sort();
        println!("{tiles} tiles median={} p95={} us", times[15], times[29]);
    }
}
