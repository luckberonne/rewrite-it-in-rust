# You can put your build options here
-include config.mk

test: test_default test_strict test_links test_strict_links
test_default: test/tests.c jsmn.h
	$(CC) $(CFLAGS) $(LDFLAGS) $< -o test/$@
	./test/$@
test_strict: test/tests.c jsmn.h
	$(CC) -DJSMN_STRICT=1 $(CFLAGS) $(LDFLAGS) $< -o test/$@
	./test/$@
test_links: test/tests.c jsmn.h
	$(CC) -DJSMN_PARENT_LINKS=1 $(CFLAGS) $(LDFLAGS) $< -o test/$@
	./test/$@
test_strict_links: test/tests.c jsmn.h
	$(CC) -DJSMN_STRICT=1 -DJSMN_PARENT_LINKS=1 $(CFLAGS) $(LDFLAGS) $< -o test/$@
	./test/$@

# Run the same C test-suite against the Rust implementation (rust/).
# Needs a Rust toolchain; one static library per macro combination.
RUST_TARGET ?= rust/target/release
test_rust: test_rust_default test_rust_strict test_rust_links test_rust_strict_links
rust_libs:
	cd rust && cargo build --release --lib
	cp $(RUST_TARGET)/libjsmn_rs.a rust/libjsmn_default.a
	cd rust && cargo build --release --lib --features strict
	cp $(RUST_TARGET)/libjsmn_rs.a rust/libjsmn_strict.a
	cd rust && cargo build --release --lib --features parent_links
	cp $(RUST_TARGET)/libjsmn_rs.a rust/libjsmn_links.a
	cd rust && cargo build --release --lib --features strict,parent_links
	cp $(RUST_TARGET)/libjsmn_rs.a rust/libjsmn_strict_links.a
test_rust_default: test/tests.c jsmn.h rust_libs
	$(CC) -DJSMN_HEADER $(CFLAGS) test/tests.c rust/libjsmn_default.a -lpthread -ldl -lm -o test/$@
	./test/$@
test_rust_strict: test/tests.c jsmn.h rust_libs
	$(CC) -DJSMN_HEADER -DJSMN_STRICT=1 $(CFLAGS) test/tests.c rust/libjsmn_strict.a -lpthread -ldl -lm -o test/$@
	./test/$@
test_rust_links: test/tests.c jsmn.h rust_libs
	$(CC) -DJSMN_HEADER -DJSMN_PARENT_LINKS=1 $(CFLAGS) test/tests.c rust/libjsmn_links.a -lpthread -ldl -lm -o test/$@
	./test/$@
test_rust_strict_links: test/tests.c jsmn.h rust_libs
	$(CC) -DJSMN_HEADER -DJSMN_STRICT=1 -DJSMN_PARENT_LINKS=1 $(CFLAGS) test/tests.c rust/libjsmn_strict_links.a -lpthread -ldl -lm -o test/$@
	./test/$@

simple_example: example/simple.c jsmn.h
	$(CC) $(LDFLAGS) $< -o $@

jsondump: example/jsondump.c jsmn.h
	$(CC) $(LDFLAGS) $< -o $@

fmt:
	clang-format -i jsmn.h test/*.[ch] example/*.[ch]

lint:
	clang-tidy jsmn.h --checks='*'

clean:
	rm -f *.o example/*.o
	rm -f simple_example
	rm -f jsondump

.PHONY: clean test test_rust rust_libs

