docker run -d \
  --name my-mysql \
  -e MYSQL_ROOT_PASSWORD=password \
  -e MYSQL_DATABASE=tx_iso \
  -p 3306:3306 \
  mysql
